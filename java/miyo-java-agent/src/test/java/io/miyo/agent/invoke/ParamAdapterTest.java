package io.miyo.agent.invoke;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertNull;
import static org.junit.Assert.assertSame;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.io.BufferedReader;
import java.io.PrintWriter;
import java.lang.reflect.Method;
import java.lang.reflect.Type;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

import org.apache.kafka.clients.consumer.ConsumerRecord;
import org.apache.kafka.common.header.Header;
import org.junit.Before;
import org.junit.Test;
import org.springframework.context.ApplicationContext;
import org.springframework.context.support.StaticApplicationContext;
import org.springframework.kafka.support.Acknowledgment;
import org.springframework.messaging.Message;

import io.miyo.agent.invoke.adapter.AdapterSession;
import io.miyo.agent.spring.ContextDiscovery;
import io.miyo.agent.spring.SpringCapture;

/**
 * 参数适配器集成测试：用真实框架类型（kafka-clients / spring-kafka /
 * javax.servlet / jakarta.servlet / spring-context / spring-messaging）验证
 * 统一接口（supports → build → report → cleanup）与诚实边界。
 */
public class ParamAdapterTest {

    /** 无 Spring 上下文（未捕获 / 非 Spring 应用）。 */
    private static final class NoContextInspector implements ContextDiscovery.ClassInspectorLike {
        @Override
        public Class<?> findLoadedClassOrNull(String name) {
            return null;
        }
    }

    public static class OrderEvent {
        public String orderId;
        public long amount;
        public String channel;
    }

    public interface PaymentGateway {
        String charge(long amount);

        boolean enabled();

        void notify(String message);
    }

    /** 业务方法签名夹具：拿到真实的泛型形参（ConsumerRecord&lt;String, OrderEvent&gt;）。 */
    public static class KafkaFixture {
        public String onWalletDeposit(ConsumerRecord<String, OrderEvent> record, Acknowledgment ack) {
            ack.acknowledge();
            return record.topic() + ":" + record.partition() + ":" + record.offset()
                    + ":" + record.key() + ":" + record.value().orderId;
        }
    }

    public static class ServletFixture {
        public String handle(javax.servlet.http.HttpServletRequest request,
                             javax.servlet.http.HttpServletResponse response) throws Exception {
            String header = request.getHeader("X-Trace-Id");
            String body = request.getParameter("name");
            if (body == null) {
                BufferedReader reader = request.getReader();
                body = reader.readLine();
            }
            request.getSession().setAttribute("user", "miyo");
            response.setStatus(201);
            response.setHeader("X-Reply", "ok");
            PrintWriter writer = response.getWriter();
            writer.print("hello " + body + " " + header);
            return body;
        }

        public String jakarta(jakarta.servlet.http.HttpServletRequest request) {
            return request.getMethod() + " " + request.getRequestURI();
        }
    }

    public static class SpringFixture {
        public String contextBeanName(ApplicationContext context) {
            return context.getBean("orderService").toString();
        }

        public String onMessage(Message<String> message) {
            return message.getPayload();
        }
    }

    private static final ContextDiscovery NO_CONTEXT = new ContextDiscovery(new NoContextInspector());

    @Before
    public void resetSpringCapture() {
        SpringCapture.resetForTests();
    }

    private static Map<String, Object> map(Object... kv) {
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        for (int i = 0; i + 1 < kv.length; i += 2) {
            out.put(String.valueOf(kv[i]), kv[i + 1]);
        }
        return out;
    }

    private static AdapterSession session(ContextDiscovery discovery) {
        return new AdapterSession(discovery);
    }

    private static Type paramType(Class<?> owner, String method, int index, Class<?>... params)
            throws Exception {
        Method m = owner.getDeclaredMethod(method, params);
        return m.getGenericParameterTypes()[index];
    }

    private static Map<String, Object> findReport(AdapterSession session, String adapterId) {
        for (Map<String, Object> report : session.collectReports()) {
            if (adapterId.equals(report.get("adapter"))) {
                return report;
            }
        }
        return null;
    }

    // ------------------------------------------------------------------
    // Kafka ConsumerRecord
    // ------------------------------------------------------------------

    @Test
    public void kafkaConsumerRecordBuildsRealKafkaRecord() throws Exception {
        AdapterSession session = session(NO_CONTEXT);
        ArgsConverter converter = new ArgsConverter(session);
        Map<String, Object> value = map(
                "topic", "wallet-deposit",
                "partition", 2,
                "offset", 100L,
                "key", "user-1",
                "value", map("orderId", "O-1", "amount", 500, "channel", "alipay"),
                "headers", map("trace-id", "trace-abc"));

        Type type = paramType(KafkaFixture.class, "onWalletDeposit", 0,
                ConsumerRecord.class, Acknowledgment.class);
        Object converted = converter.convert(value, ConsumerRecord.class, type);
        assertTrue(converted instanceof ConsumerRecord);
        ConsumerRecord<?, ?> record = (ConsumerRecord<?, ?>) converted;

        assertEquals("wallet-deposit", record.topic());
        assertEquals(2, record.partition());
        assertEquals(100L, record.offset());
        assertEquals("user-1", record.key());
        assertTrue("value 应按 ConsumerRecord<String, OrderEvent> 泛型转成 DTO",
                record.value() instanceof OrderEvent);
        OrderEvent event = (OrderEvent) record.value();
        assertEquals("O-1", event.orderId);
        assertEquals(500L, event.amount);
        assertEquals("alipay", event.channel);

        Header header = record.headers().lastHeader("trace-id");
        assertNotNull(header);
        assertEquals("trace-abc", new String(header.value(), StandardCharsets.UTF_8));

        Map<String, Object> report = findReport(session, "kafka_consumer_record");
        assertNotNull(report);
        assertEquals(Boolean.FALSE, report.get("mock"));
        assertEquals("wallet-deposit", report.get("topic"));
        assertEquals(2, report.get("partition"));
        assertEquals(100L, report.get("offset"));
    }

    @Test
    public void kafkaConsumerRecordWithoutHeadersUsesShortConstructor() throws Exception {
        AdapterSession session = session(NO_CONTEXT);
        ArgsConverter converter = new ArgsConverter(session);
        Type type = paramType(KafkaFixture.class, "onWalletDeposit", 0,
                ConsumerRecord.class, Acknowledgment.class);
        ConsumerRecord<?, ?> record = (ConsumerRecord<?, ?>) converter.convert(
                map("topic", "t1", "key", "k", "value", map("orderId", "O-2")),
                ConsumerRecord.class, type);
        assertEquals("t1", record.topic());
        assertEquals(0, record.partition());
        assertEquals(0L, record.offset());
        assertEquals("O-2", ((OrderEvent) record.value()).orderId);
        assertEquals(0, record.headers().toArray().length);
    }

    @Test
    public void kafkaConsumerRecordRequiresTopicAndObjectConfig() {
        ArgsConverter converter = new ArgsConverter(session(NO_CONTEXT));
        try {
            converter.convert(map("partition", 0), ConsumerRecord.class, null);
            fail("缺少 topic 必须报错");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("topic"));
        }
        try {
            converter.convert("not-an-object", ConsumerRecord.class, null);
            fail("非对象配置必须报错");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("JSON 对象"));
        }
    }

    // ------------------------------------------------------------------
    // Kafka Acknowledgment（Mock）
    // ------------------------------------------------------------------

    @Test
    public void kafkaAcknowledgmentMockRecordsAcknowledgeCalls() throws Exception {
        AdapterSession session = session(NO_CONTEXT);
        ArgsConverter converter = new ArgsConverter(session);
        Object converted = converter.convert(new LinkedHashMap<String, Object>(),
                Acknowledgment.class, null);
        assertTrue(converted instanceof Acknowledgment);
        Acknowledgment ack = (Acknowledgment) converted;

        // 诚实边界：toString 明确标注 mock
        assertTrue(ack.toString().contains("mock=true"));

        ack.acknowledge();
        ack.acknowledge();

        Map<String, Object> report = findReport(session, "kafka_acknowledgment");
        assertNotNull(report);
        assertEquals(Boolean.TRUE, report.get("mock"));
        assertEquals(2, report.get("acknowledge_count"));
        assertEquals(Boolean.TRUE, report.get("acknowledged"));
        assertEquals(Boolean.FALSE, report.get("failed"));
        @SuppressWarnings("unchecked")
        List<String> calls = (List<String>) report.get("calls");
        assertEquals(2, calls.size());
        assertEquals("acknowledge", calls.get(0));
        String note = String.valueOf(report.get("note"));
        assertTrue("必须明确说明不提交位点 / 不代表真实上下文",
                note.contains("不提交") && note.contains("不代表真实 Kafka 消费上下文"));
    }

    @Test
    public void kafkaAcknowledgmentMockCanSimulateFailure() {
        AdapterSession session = session(NO_CONTEXT);
        ArgsConverter converter = new ArgsConverter(session);
        Acknowledgment ack = (Acknowledgment) converter.convert(
                map("failOnAcknowledge", true, "failMessage", "broker down"),
                Acknowledgment.class, null);
        try {
            ack.acknowledge();
            fail("failOnAcknowledge=true 时 acknowledge 应抛异常");
        } catch (IllegalStateException e) {
            assertEquals("broker down", e.getMessage());
        }
        Map<String, Object> report = findReport(session, "kafka_acknowledgment");
        assertEquals(Boolean.TRUE, report.get("failed"));
        assertEquals(1, report.get("acknowledge_count"));
    }

    @Test
    public void kafkaAcknowledgmentIsNotBuiltWhenUnused() {
        AdapterSession session = session(NO_CONTEXT);
        assertNull(findReport(session, "kafka_acknowledgment"));
    }

    // ------------------------------------------------------------------
    // Servlet（javax + jakarta）
    // ------------------------------------------------------------------

    @Test
    public void servletRequestAndResponseMockCaptureData() throws Exception {
        AdapterSession session = session(NO_CONTEXT);
        ArgsConverter converter = new ArgsConverter(session);

        javax.servlet.http.HttpServletRequest request = (javax.servlet.http.HttpServletRequest)
                converter.convert(map(
                        "method", "post",
                        "uri", "/api/orders",
                        "headers", map("X-Trace-Id", "trace-1", "Content-Type", "application/json"),
                        "parameters", map("name", "miyo"),
                        "body", "{\"a\":1}",
                        "attributes", map("tenant", "t-1")),
                        javax.servlet.http.HttpServletRequest.class, null);
        assertEquals("POST", request.getMethod());
        assertEquals("/api/orders", request.getRequestURI());
        assertEquals("trace-1", request.getHeader("x-trace-id"));
        assertEquals("application/json", request.getContentType());
        assertEquals("miyo", request.getParameter("name"));
        assertEquals("t-1", request.getAttribute("tenant"));
        assertTrue(request.getReader().readLine().contains("\"a\":1"));
        assertNotNull(request.getSession());
        assertTrue(request.toString().contains("mock=true"));

        try {
            request.getInputStream();
            fail("getInputStream 必须明确不支持");
        } catch (UnsupportedOperationException e) {
            assertTrue(e.getMessage().contains("getInputStream"));
            assertTrue(e.getMessage().contains("getReader"));
        }

        javax.servlet.http.HttpServletResponse response = (javax.servlet.http.HttpServletResponse)
                converter.convert(map("status", 200, "contentType", "text/plain"),
                        javax.servlet.http.HttpServletResponse.class, null);
        response.setStatus(201);
        response.setHeader("X-Reply", "ok");
        response.getWriter().print("hello");
        try {
            response.getOutputStream();
            fail("getOutputStream 必须明确不支持");
        } catch (UnsupportedOperationException e) {
            assertTrue(e.getMessage().contains("getOutputStream"));
            assertTrue(e.getMessage().contains("getWriter"));
        }

        Map<String, Object> reqReport = findReport(session, "servlet_request");
        assertNotNull(reqReport);
        assertEquals(Boolean.TRUE, reqReport.get("mock"));
        assertEquals("POST", reqReport.get("method"));
        assertEquals("/api/orders", reqReport.get("uri"));
        assertNotNull("请求内会话应附带报告", reqReport.get("session"));

        Map<String, Object> respReport = findReport(session, "servlet_response");
        assertNotNull(respReport);
        assertEquals(Boolean.TRUE, respReport.get("mock"));
        assertEquals(201, respReport.get("status"));
        assertEquals("hello", respReport.get("body"));
        assertEquals(Boolean.TRUE, respReport.get("writer_used"));
        assertNotNull(respReport.get("headers"));
        String note = String.valueOf(respReport.get("note"));
        assertTrue(note.contains("不代表真实 Servlet 响应"));
    }

    @Test
    public void jakartaServletRequestIsSupported() {
        AdapterSession session = session(NO_CONTEXT);
        ArgsConverter converter = new ArgsConverter(session);
        jakarta.servlet.http.HttpServletRequest request = (jakarta.servlet.http.HttpServletRequest)
                converter.convert(map("method", "get", "uri", "/jakarta/ping"),
                        jakarta.servlet.http.HttpServletRequest.class, null);
        assertEquals("GET", request.getMethod());
        assertEquals("/jakarta/ping", request.getRequestURI());
        Map<String, Object> report = findReport(session, "servlet_request");
        assertNotNull(report);
        assertEquals(Boolean.TRUE, report.get("mock"));
    }

    @Test
    public void servletSessionMockTracksAttributes() {
        AdapterSession session = session(NO_CONTEXT);
        ArgsConverter converter = new ArgsConverter(session);
        javax.servlet.http.HttpSession httpSession = (javax.servlet.http.HttpSession)
                converter.convert(map("id", "s-1", "attributes", map("a", "1")),
                        javax.servlet.http.HttpSession.class, null);
        assertEquals("s-1", httpSession.getId());
        assertEquals("1", httpSession.getAttribute("a"));
        httpSession.setAttribute("b", "2");
        httpSession.invalidate();
        Map<String, Object> report = findReport(session, "servlet_session");
        assertNotNull(report);
        assertEquals(Boolean.TRUE, report.get("mock"));
        assertEquals(Boolean.TRUE, report.get("invalidated"));
    }

    // ------------------------------------------------------------------
    // Spring ApplicationContext / Message
    // ------------------------------------------------------------------

    @Test
    public void springApplicationContextWithoutContextReportsHonestError() {
        ArgsConverter converter = new ArgsConverter(session(NO_CONTEXT));
        try {
            converter.convert(new LinkedHashMap<String, Object>(),
                    ApplicationContext.class, null);
            fail("无上下文时必须报错而不是伪造");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("未找到活动的 Spring 容器上下文"));
            assertTrue(e.getMessage().contains("不会用 Mock 伪造"));
        }
    }

    @Test
    public void springApplicationContextInjectsRealCapturedContext() {
        StaticApplicationContext context = new StaticApplicationContext();
        context.getBeanFactory().registerSingleton("orderService", "order-bean");
        SpringCapture.capture(context);

        ContextDiscovery discovery = new ContextDiscovery(new NoContextInspector());
        AdapterSession session = session(discovery);
        ArgsConverter converter = new ArgsConverter(session);
        Object converted = converter.convert(new LinkedHashMap<String, Object>(),
                ApplicationContext.class, null);
        assertSame("必须注入真实上下文实例", context, converted);

        Map<String, Object> report = findReport(session, "spring_application_context");
        assertNotNull(report);
        assertEquals(Boolean.FALSE, report.get("mock"));
        assertEquals(StaticApplicationContext.class.getName(), report.get("context_class"));
    }

    @Test
    public void springMessageBuildsGenericMessageWithPayloadAndHeaders() throws Exception {
        AdapterSession session = session(NO_CONTEXT);
        ArgsConverter converter = new ArgsConverter(session);
        Type type = paramType(SpringFixture.class, "onMessage", 0, Message.class);
        Object converted = converter.convert(
                map("payload", "hello", "headers", map("kafka_receivedTopic", "t1")),
                Message.class, type);
        assertTrue(converted instanceof Message);
        Message<?> message = (Message<?>) converted;
        assertEquals("hello", message.getPayload());
        assertEquals("t1", message.getHeaders().get("kafka_receivedTopic"));
        Map<String, Object> report = findReport(session, "spring_message");
        assertNotNull(report);
        assertEquals(Boolean.FALSE, report.get("mock"));
    }

    // ------------------------------------------------------------------
    // 自定义接口 Mock
    // ------------------------------------------------------------------

    @Test
    public void interfaceMockRequiresExplicitMarker() {
        ArgsConverter converter = new ArgsConverter(session(NO_CONTEXT));
        try {
            converter.convert(map("amount", 100), PaymentGateway.class, null);
            fail("未声明 __mock 的接口配置必须报错");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("__mock"));
            assertTrue(e.getMessage().contains(PaymentGateway.class.getName()));
        }
        try {
            converter.convert("x", PaymentGateway.class, null);
            fail("非对象配置必须报错");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("Mock 配置 JSON 对象"));
        }
    }

    @Test
    public void interfaceMockReturnsConfiguredValuesAndRecordsCalls() {
        AdapterSession session = session(NO_CONTEXT);
        ArgsConverter converter = new ArgsConverter(session);
        PaymentGateway gateway = (PaymentGateway) converter.convert(map(
                "__mock", true,
                "returns", map("charge", "charged", "enabled", true),
                "throws", map("notify", "notify failed")),
                PaymentGateway.class, null);
        assertTrue(gateway.toString().contains("mock=true"));
        assertEquals("charged", gateway.charge(100L));
        assertTrue(gateway.enabled());
        try {
            gateway.notify("hi");
            fail("throws 配置的方法应抛异常");
        } catch (IllegalStateException e) {
            assertEquals("notify failed", e.getMessage());
        }
        Map<String, Object> report = findReport(session, "interface_mock");
        assertNotNull(report);
        assertEquals(Boolean.TRUE, report.get("mock"));
        @SuppressWarnings("unchecked")
        List<String> calls = (List<String>) report.get("calls");
        assertEquals(3, calls.size());
        assertEquals("charge", calls.get(0));
        assertEquals("enabled", calls.get(1));
        assertEquals("notify", calls.get(2));
        assertTrue(String.valueOf(report.get("note")).contains("不代表真实业务实现"));
    }

    @Test
    public void interfaceMockDefaultValuesWhenNotConfigured() {
        AdapterSession session = session(NO_CONTEXT);
        ArgsConverter converter = new ArgsConverter(session);
        PaymentGateway gateway = (PaymentGateway) converter.convert(
                map("__mock", true), PaymentGateway.class, null);
        assertEquals("", gateway.charge(1L));
        assertFalse(gateway.enabled());
        gateway.notify("noop");
        assertNotNull(findReport(session, "interface_mock"));
    }

    // ------------------------------------------------------------------
    // 不支持类型的明确提示
    // ------------------------------------------------------------------

    public interface UnsupportedContract {
        void run();
    }

    public static abstract class AbstractThing {
        public abstract String name();
    }

    @Test
    public void unsupportedParameterTypesGiveActionableMessage() {
        ArgsConverter converter = new ArgsConverter(session(NO_CONTEXT));
        try {
            converter.convert(map("x", 1), AbstractThing.class, null);
            fail("抽象类无适配器时必须明确报错");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("抽象类"));
            assertTrue(e.getMessage().contains("参数适配器"));
            assertTrue(e.getMessage().contains("Mock 配置"));
        }
        // 无适配器会话（基础转换）下接口类型同样给出明确提示
        ArgsConverter plain = new ArgsConverter();
        try {
            plain.convert(map("x", 1), UnsupportedContract.class, null);
            fail("接口无适配器时必须明确报错");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("接口类型"));
            assertTrue(e.getMessage().contains("未启用参数适配器"));
        }
    }

    @Test
    public void adapterListIsExtensibleAndOrdered() {
        AdapterSession session = session(NO_CONTEXT);
        List<String> ids = new ArrayList<String>();
        for (String id : new String[]{"kafka_consumer_record", "kafka_producer_record",
                "kafka_acknowledgment", "servlet_request", "servlet_response",
                "servlet_session", "spring_application_context", "spring_message",
                "interface_mock"}) {
            assertNotNull("适配器应已注册：" + id, session.adapterById(id));
            ids.add(id);
        }
        assertEquals(9, ids.size());
    }
}
