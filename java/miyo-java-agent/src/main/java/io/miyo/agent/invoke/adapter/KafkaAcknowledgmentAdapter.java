package io.miyo.agent.invoke.adapter;

import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * Kafka Acknowledgment Mock 适配器。
 *
 * 诚实边界：这是**调试用 Mock**，只记录 acknowledge 是否被调用、调用了几次、
 * 调用顺序；它不会提交任何 Kafka 位点，也不代表真实消费上下文。响应里的
 * adapter_reports 会带 mock=true 与 note，UI 必须明确标注。
 *
 * 支持配置（参数 JSON 对象，可省略）：
 *   { "failOnAcknowledge": true, "failMessage": "..." }  —— 模拟 acknowledge 抛异常
 */
public final class KafkaAcknowledgmentAdapter implements ParamAdapter {

    public static final String ID = "kafka_acknowledgment";

    private boolean used;
    private int acknowledgeCount;
    private final List<String> calls = new ArrayList<String>();
    private boolean failed;

    @Override
    public String id() {
        return ID;
    }

    @Override
    public boolean supports(Class<?> target, String typeName) {
        if (typeName != null && typeName.equals("org.springframework.kafka.support.Acknowledgment")) {
            return true;
        }
        return target != null && target.isInterface()
                && "Acknowledgment".equals(MockSupport.simpleName(target.getName()))
                && target.getName().toLowerCase().contains("kafka");
    }

    @Override
    public Object build(AdapterContext context, Object value, Class<?> target,
                        java.lang.reflect.Type genericHint) {
        used = true;
        final Map<String, Object> config = MockSupport.asMap(value, "Kafka Acknowledgment Mock 配置");
        final boolean failOnAck = MockSupport.asBoolean(config, "failOnAcknowledge", false);
        final String failMessage = MockSupport.asString(config, "failMessage",
                "模拟 Acknowledgment.acknowledge 失败（Mock 配置 failOnAcknowledge=true）");
        return MockSupport.proxy(target, new InvocationHandler() {
            @Override
            public Object invoke(Object proxy, Method method, Object[] args) {
                String name = method.getName();
                calls.add(name);
                if ("acknowledge".equals(name)) {
                    acknowledgeCount++;
                    if (failOnAck) {
                        failed = true;
                        throw new IllegalStateException(failMessage);
                    }
                    return null;
                }
                return MockSupport.defaultValue(method.getReturnType());
            }

            @Override
            public String toString() {
                return "MiyoMockAcknowledgment(mock=true)";
            }
        });
    }

    @Override
    public Map<String, Object> report() {
        if (!used) {
            return null;
        }
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("adapter", ID);
        out.put("mock", true);
        out.put("acknowledge_count", acknowledgeCount);
        out.put("acknowledged", acknowledgeCount > 0);
        out.put("failed", failed);
        out.put("calls", new ArrayList<String>(calls));
        out.put("note", "Mock Acknowledgment：仅记录 acknowledge 调用，不提交 Kafka 位点，"
                + "不代表真实 Kafka 消费上下文");
        return out;
    }
}
