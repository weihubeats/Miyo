package io.miyo.agent.invoke;

import static com.example.wallet.WalletFixtures.ExplodingCtor;
import static com.example.wallet.WalletFixtures.MathUtil;
import static com.example.wallet.WalletFixtures.OnlyArgCtor;
import static com.example.wallet.WalletFixtures.OverloadedCtor;
import static com.example.wallet.WalletFixtures.PaymentGateway;
import static com.example.wallet.WalletFixtures.WalletDepositConsumer;
import static com.example.wallet.WalletFixtures.WalletService;
import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.lang.instrument.Instrumentation;
import java.lang.reflect.Proxy;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

import org.apache.kafka.clients.consumer.ConsumerRecord;
import org.junit.After;
import org.junit.Before;
import org.junit.Test;
import org.springframework.context.ApplicationContext;
import org.springframework.context.support.StaticApplicationContext;
import org.springframework.kafka.support.Acknowledgment;

import com.example.wallet.WalletFixtures;

import io.miyo.agent.AgentArgs;
import io.miyo.agent.AgentState;
import io.miyo.agent.inspect.ClassInspector;
import io.miyo.agent.ipc.IpcException;
import io.miyo.agent.ipc.Protocol;
import io.miyo.agent.spring.ContextDiscovery;
import io.miyo.agent.spring.SpringCapture;

/**
 * 任务五验收集成测试（真实 InvocationEngine + 真实框架类型，不启动目标 JVM）：
 * 1. 静态方法调用；
 * 2. 普通 POJO 实例方法调用（含构造参数 / 构造失败原因 / 重载构造器）；
 * 3. Spring Bean 方法调用（命中真实捕获上下文中的同一个 Bean 实例）；
 * 4. Kafka ConsumerRecord 参数构造；
 * 5. Kafka Acknowledgment Mock（记录 acknowledge 调用 + 失败仍回传报告）；
 * 6. 不支持参数的明确提示 + 接口 Mock 配置。
 */
public class InvocationEngineTest {

    private static final String TOKEN =
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    private Path infoFile;
    private ClassInspector inspector;
    private ContextDiscovery discovery;
    private InvocationEngine engine;
    private WalletService beanInstance;
    private StaticApplicationContext springContext;

    @Before
    public void setUp() throws Exception {
        SpringCapture.resetForTests();
        infoFile = Files.createTempFile("miyo-agent-test-", ".info");
        AgentState.initialize(AgentArgs.parse("token=" + TOKEN), infoFile);

        final Class<?>[] loaded = new Class<?>[]{
                MathUtil.class, WalletService.class, OnlyArgCtor.class, OverloadedCtor.class,
                ExplodingCtor.class, WalletDepositConsumer.class,
                WalletFixtures.ContextProbe.class, WalletFixtures.OrderEvent.class,
                ConsumerRecord.class, Acknowledgment.class,
                ApplicationContext.class, StaticApplicationContext.class,
        };
        Instrumentation instrumentation = (Instrumentation) Proxy.newProxyInstance(
                InvocationEngineTest.class.getClassLoader(),
                new Class<?>[]{Instrumentation.class},
                new java.lang.reflect.InvocationHandler() {
                    @Override
                    public Object invoke(Object proxy, java.lang.reflect.Method method,
                                         Object[] args) {
                        String name = method.getName();
                        if ("getAllLoadedClasses".equals(name)
                                || "getInitiatedClasses".equals(name)) {
                            return loaded;
                        }
                        if ("getObjectSize".equals(name)) {
                            return 0L;
                        }
                        Class<?> type = method.getReturnType();
                        if (type == boolean.class) {
                            return Boolean.FALSE;
                        }
                        if (type == int.class) {
                            return 0;
                        }
                        if (type == long.class) {
                            return 0L;
                        }
                        return null;
                    }
                });

        inspector = new ClassInspector(instrumentation);
        discovery = new ContextDiscovery(inspector);

        beanInstance = new WalletService("bean");
        springContext = new StaticApplicationContext();
        springContext.getBeanFactory().registerSingleton("walletService", beanInstance);
        SpringCapture.capture(springContext);

        engine = new InvocationEngine(inspector,
                new InstanceResolver(discovery, false), AgentState.current(), discovery);
    }

    @After
    public void tearDown() {
        SpringCapture.resetForTests();
        if (infoFile != null) {
            try {
                Files.deleteIfExists(infoFile);
            } catch (Exception ignored) {
                // 测试临时文件清理失败不影响用例结果
            }
        }
    }

    private static Map<String, Object> map(Object... kv) {
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        for (int i = 0; i + 1 < kv.length; i += 2) {
            out.put(String.valueOf(kv[i]), kv[i + 1]);
        }
        return out;
    }

    private Map<String, Object> invoke(String className, String methodName,
                                       List<String> paramTypes, List<Object> args,
                                       Map<String, Object> instance) {
        Map<String, Object> params = new LinkedHashMap<String, Object>();
        params.put("invocation_id", "inv-" + System.nanoTime());
        params.put("class", className);
        params.put("method", methodName);
        params.put("param_types", paramTypes);
        params.put("args", args);
        params.put("instance", instance);
        params.put("timeout_ms", 5_000L);
        return engine.invoke(params);
    }

    @SuppressWarnings("unchecked")
    private static Map<String, Object> reportOf(Map<String, Object> response, String adapterId) {
        Object reports = response.get("adapter_reports");
        if (!(reports instanceof List)) {
            return null;
        }
        for (Object item : (List<Object>) reports) {
            if (item instanceof Map
                    && adapterId.equals(((Map<String, Object>) item).get("adapter"))) {
                return (Map<String, Object>) item;
            }
        }
        return null;
    }

    // 1. 静态方法
    @Test
    public void staticMethodIsInvokedDirectly() {
        Map<String, Object> response = invoke(MathUtil.class.getName(), "add",
                Arrays.asList("int", "int"), Arrays.<Object>asList(2, 3),
                map("kind", "static"));
        assertEquals("success", response.get("status"));
        assertEquals(5, response.get("result"));
        assertEquals("static", response.get("instance_kind"));
        assertEquals(Boolean.FALSE, response.get("void"));
    }

    // 2. 普通 POJO 实例方法（含构造参数）
    @Test
    public void pojoInstanceMethodWithConstructorArgs() {
        Map<String, Object> response = invoke(WalletService.class.getName(), "deposit",
                Arrays.asList("java.lang.String", "long"),
                Arrays.<Object>asList("u1", 100L),
                map("kind", "new", "consent", true, "constructor_args", Arrays.<Object>asList("vip")));
        assertEquals("success", response.get("status"));
        assertEquals("vip:u1:100:0", response.get("result"));
        assertEquals("new", response.get("instance_kind"));
        assertEquals(WalletService.class.getName(), response.get("instance_type"));
    }

    @Test
    public void pojoInstanceMethodWithNoArgConstructorStillWorks() {
        Map<String, Object> response = invoke(WalletService.class.getName(), "deposit",
                Arrays.asList("java.lang.String", "long"),
                Arrays.<Object>asList("u2", 7L),
                map("kind", "new", "consent", true));
        assertEquals("success", response.get("status"));
        assertEquals("default:u2:7:0", response.get("result"));
    }

    @Test
    public void constructorParamTypesSelectOverload() {
        Map<String, Object> response = invoke(OverloadedCtor.class.getName(), "ping",
                new ArrayList<String>(), new ArrayList<Object>(),
                map("kind", "new", "consent", true,
                        "constructor_args", Arrays.<Object>asList("hello"),
                        "constructor_param_types", Arrays.asList("java.lang.String")));
        assertEquals("success", response.get("status"));
        assertEquals("string:hello", response.get("result"));
    }

    @Test
    public void ambiguousConstructorRequiresParamTypes() {
        try {
            invoke(OverloadedCtor.class.getName(), "ping", new ArrayList<String>(),
                    new ArrayList<Object>(),
                    map("kind", "new", "consent", true,
                            "constructor_args", Arrays.<Object>asList(1)));
            fail("同参数个数重载构造器必须要求 constructor_param_types");
        } catch (IpcException e) {
            assertEquals(Protocol.ERR_BAD_ARGUMENTS, e.code());
            assertTrue(e.getMessage().contains("constructor_param_types"));
            assertTrue(e.getMessage().contains("OverloadedCtor(int)"));
            assertTrue(e.getMessage().contains("OverloadedCtor(String)"));
        }
    }

    @Test
    public void missingConstructorArgsListsAvailableConstructors() {
        try {
            invoke(OnlyArgCtor.class.getName(), "ping", new ArrayList<String>(),
                    new ArrayList<Object>(), map("kind", "new", "consent", true));
            fail("无无参构造且未给构造参数必须报错");
        } catch (IpcException e) {
            assertEquals(Protocol.ERR_UNSUPPORTED, e.code());
            assertTrue(e.getMessage().contains("没有无参构造"));
            assertTrue(e.getMessage().contains("OnlyArgCtor(String)"));
            assertTrue(e.getMessage().contains("constructor_args"));
        }
    }

    @Test
    public void constructorArgConversionFailureIsReported() {
        try {
            invoke(WalletService.class.getName(), "deposit",
                    Arrays.asList("java.lang.String", "long"),
                    Arrays.<Object>asList("u1", 1L),
                    map("kind", "new", "consent", true,
                            "constructor_args", Arrays.<Object>asList("vip", "not-a-number")));
            fail("构造参数类型不匹配必须报错");
        } catch (IpcException e) {
            assertEquals(Protocol.ERR_BAD_ARGUMENTS, e.code());
            assertTrue(e.getMessage().contains("第 2 个构造参数转换失败"));
        }
    }

    @Test
    public void constructorThrowingIsBusinessFailure() {
        Map<String, Object> response = invoke(ExplodingCtor.class.getName(), "ping",
                new ArrayList<String>(), new ArrayList<Object>(),
                map("kind", "new", "consent", true,
                        "constructor_args", Arrays.<Object>asList("bad")));
        assertEquals("failed", response.get("status"));
        @SuppressWarnings("unchecked")
        Map<String, Object> exception = (Map<String, Object>) response.get("exception");
        assertNotNull(exception);
        assertEquals("java.lang.IllegalStateException", exception.get("exception_type"));
        assertEquals("boom: bad", exception.get("message"));
    }

    @Test
    public void newInstanceWithoutConsentIsRejected() {
        try {
            invoke(WalletService.class.getName(), "deposit",
                    Arrays.asList("java.lang.String", "long"),
                    Arrays.<Object>asList("u1", 1L), map("kind", "new"));
            fail("无 consent 新建实例必须报错");
        } catch (IpcException e) {
            assertEquals(Protocol.ERR_CONSENT_REQUIRED, e.code());
        }
    }

    // 3. Spring Bean
    @Test
    public void springBeanMethodUsesRealCapturedBeanInstance() {
        Map<String, Object> response = invoke(WalletService.class.getName(), "deposit",
                Arrays.asList("java.lang.String", "long"),
                Arrays.<Object>asList("u3", 50L), map("kind", "bean"));
        assertEquals("success", response.get("status"));
        assertEquals("bean:u3:50:0", response.get("result"));
        assertEquals("bean", response.get("instance_kind"));
        assertEquals("必须调用容器里真实运行的 Bean 实例", 1, beanInstance.calls);
    }

    @Test
    public void springContextAdapterInjectsRealContextIntoStaticMethod() {
        Map<String, Object> response = invoke(WalletFixtures.ContextProbe.class.getName(),
                "containsWallet",
                Arrays.asList(ApplicationContext.class.getName()),
                Arrays.<Object>asList(new LinkedHashMap<String, Object>()),
                map("kind", "static"));
        assertEquals("success", response.get("status"));
        assertEquals("true", response.get("result"));
        Map<String, Object> report = reportOf(response, "spring_application_context");
        assertNotNull(report);
        assertEquals(Boolean.FALSE, report.get("mock"));
        assertEquals(StaticApplicationContext.class.getName(), report.get("context_class"));
    }

    // 4 + 5. Kafka ConsumerRecord + Acknowledgment Mock
    @Test
    public void kafkaConsumerMethodRunsWithRecordAndAckMock() {
        Map<String, Object> record = map(
                "topic", "wallet-deposit",
                "partition", 1,
                "offset", 42L,
                "key", "user-9",
                "value", map("orderId", "O-9", "amount", 999),
                "headers", map("trace-id", "trace-9"));
        Map<String, Object> response = invoke(WalletDepositConsumer.class.getName(),
                "onWalletDeposit",
                Arrays.asList(ConsumerRecord.class.getName(), Acknowledgment.class.getName()),
                Arrays.<Object>asList(record, new LinkedHashMap<String, Object>()),
                map("kind", "new", "consent", true));
        assertEquals("success", response.get("status"));
        assertEquals("wallet-deposit:1:42:O-9", response.get("result"));

        Map<String, Object> recordReport = reportOf(response, "kafka_consumer_record");
        assertNotNull(recordReport);
        assertEquals(Boolean.FALSE, recordReport.get("mock"));
        assertEquals("wallet-deposit", recordReport.get("topic"));

        Map<String, Object> ackReport = reportOf(response, "kafka_acknowledgment");
        assertNotNull(ackReport);
        assertEquals(Boolean.TRUE, ackReport.get("mock"));
        assertEquals(1, ackReport.get("acknowledge_count"));
        assertEquals(Boolean.TRUE, ackReport.get("acknowledged"));
        assertTrue(String.valueOf(ackReport.get("note")).contains("不提交"));
    }

    @Test
    public void businessFailureStillReturnsAdapterReports() {
        Map<String, Object> record = map("topic", "t", "value", map("orderId", "O-1"));
        Map<String, Object> response = invoke(WalletDepositConsumer.class.getName(),
                "onDepositFailAfterAck",
                Arrays.asList(ConsumerRecord.class.getName(), Acknowledgment.class.getName()),
                Arrays.<Object>asList(record, new LinkedHashMap<String, Object>()),
                map("kind", "new", "consent", true));
        assertEquals("failed", response.get("status"));
        @SuppressWarnings("unchecked")
        Map<String, Object> exception = (Map<String, Object>) response.get("exception");
        assertEquals("java.lang.IllegalStateException", exception.get("exception_type"));
        assertEquals("business failed after ack", exception.get("message"));
        Map<String, Object> ackReport = reportOf(response, "kafka_acknowledgment");
        assertNotNull("业务异常后仍应回传 acknowledge 调用记录", ackReport);
        assertEquals(1, ackReport.get("acknowledge_count"));
    }

    // 6. 不支持参数 / 接口 Mock
    @Test
    public void unsupportedInterfaceParameterGivesClearError() {
        try {
            invoke(WalletDepositConsumer.class.getName(), "acceptGateway",
                    Arrays.asList(PaymentGateway.class.getName()),
                    Arrays.<Object>asList(map("amount", 10)),
                    map("kind", "new", "consent", true));
            fail("未声明 __mock 的接口参数必须给出明确错误");
        } catch (IpcException e) {
            assertEquals(Protocol.ERR_BAD_ARGUMENTS, e.code());
            assertTrue(e.getMessage().contains("第 1 个参数转换失败"));
            assertTrue(e.getMessage().contains("接口类型"));
            assertTrue(e.getMessage().contains("__mock"));
        }
    }

    @Test
    public void interfaceMockParameterIsUsable() {
        Map<String, Object> response = invoke(WalletDepositConsumer.class.getName(),
                "acceptGateway",
                Arrays.asList(PaymentGateway.class.getName()),
                Arrays.<Object>asList(map("__mock", true,
                        "returns", map("charge", "charged-ok"))),
                map("kind", "new", "consent", true));
        assertEquals("success", response.get("status"));
        assertEquals("charged-ok", response.get("result"));
        Map<String, Object> report = reportOf(response, "interface_mock");
        assertNotNull(report);
        assertEquals(Boolean.TRUE, report.get("mock"));
        assertNotNull(report.get("calls"));
        assertFalse(((List<?>) report.get("calls")).isEmpty());
    }

    @Test
    public void constructorsInfoListsParamsWithInferredNames() {
        List<Map<String, Object>> constructors =
                InstanceResolver.constructorsInfo(WalletService.class);
        assertEquals(3, constructors.size());
        boolean hasOneArg = false;
        for (Map<String, Object> ctor : constructors) {
            @SuppressWarnings("unchecked")
            List<String> types = (List<String>) ctor.get("param_types");
            if (types.size() == 1 && "java.lang.String".equals(types.get(0))) {
                hasOneArg = true;
                @SuppressWarnings("unchecked")
                List<Map<String, Object>> params = (List<Map<String, Object>>) ctor.get("params");
                assertEquals("arg0", params.get(0).get("name"));
                assertEquals(Boolean.TRUE, params.get(0).get("inferred_name"));
            }
        }
        assertTrue("应包含 WalletService(String) 构造器", hasOneArg);
    }

    // 任务六：执行元数据与耗时分段（真实反射调用，非空壳）
    @Test
    public void executionMetadataIsReturnedForEveryResponse() {
        Map<String, Object> response = invoke(MathUtil.class.getName(), "add",
                Arrays.asList("int", "int"), Arrays.<Object>asList(2, 3),
                map("kind", "static"));

        assertNotNull(response.get("thread_name"));
        assertTrue(((String) response.get("thread_name")).length() > 0);
        assertTrue(response.get("thread_id") instanceof Number);
        assertTrue(response.get("pid") instanceof Number);
        assertEquals(MathUtil.class.getName(), response.get("class_name"));
        assertEquals("add", response.get("method_name"));
        assertEquals(2, response.get("param_count"));
        assertEquals("int", response.get("return_type"));
        String signature = (String) response.get("method_signature");
        assertNotNull(signature);
        assertTrue(signature.contains("MathUtil#add(int, int)"));
    }

    @Test
    public void timingBreakdownCoversPrepareInvokeAndTotal() {
        Map<String, Object> response = invoke(MathUtil.class.getName(), "add",
                Arrays.asList("int", "int"), Arrays.<Object>asList(2, 3),
                map("kind", "static"));

        long prepare = ((Number) response.get("prepare_ms")).longValue();
        long invokeMs = ((Number) response.get("invoke_ms")).longValue();
        long total = ((Number) response.get("duration_ms")).longValue();
        assertTrue("prepare_ms 应非负", prepare >= 0);
        assertTrue("invoke_ms 应非负", invokeMs >= 0);
        assertTrue("duration_ms 应为总耗时且不小于各分段", total >= prepare && total >= invokeMs);
    }

    @Test
    public void metadataAndTimingSurviveFailure() {
        Map<String, Object> response = invoke(ExplodingCtor.class.getName(), "ping",
                new ArrayList<String>(), new ArrayList<Object>(),
                map("kind", "new", "consent", true,
                        "constructor_args", Arrays.<Object>asList("boom"),
                        "constructor_param_types", Arrays.<Object>asList("java.lang.String")));

        assertEquals("failed", response.get("status"));
        assertNotNull(response.get("exception"));
        assertNotNull(response.get("thread_name"));
        assertNotNull(response.get("method_signature"));
        assertEquals(0, response.get("param_count"));
        assertTrue(response.get("prepare_ms") instanceof Number);
        assertTrue(response.get("invoke_ms") instanceof Number);
        assertTrue(response.get("duration_ms") instanceof Number);
    }
}
