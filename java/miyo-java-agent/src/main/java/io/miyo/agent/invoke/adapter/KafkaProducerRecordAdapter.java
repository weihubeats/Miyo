package io.miyo.agent.invoke.adapter;

import java.lang.reflect.Constructor;
import java.lang.reflect.Type;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Kafka ProducerRecord 适配器（纯反射）。
 *
 * JSON：{ "topic": "...", "partition": 0（可空）, "key": ..., "value": ..., "headers": {...} }
 */
public final class KafkaProducerRecordAdapter implements ParamAdapter {

    public static final String ID = "kafka_producer_record";
    private static final String PRODUCER_RECORD =
            "org.apache.kafka.clients.producer.ProducerRecord";

    private boolean used;
    private String topic;

    @Override
    public String id() {
        return ID;
    }

    @Override
    public boolean supports(Class<?> target, String typeName) {
        if (typeName != null && typeName.equals(PRODUCER_RECORD)) {
            return true;
        }
        return target != null && PRODUCER_RECORD.equals(target.getName());
    }

    @Override
    public Object build(AdapterContext context, Object value, Class<?> target, Type genericHint)
            throws Exception {
        if (!(value instanceof Map)) {
            throw new IllegalArgumentException(
                    "Kafka ProducerRecord 参数必须是 JSON 对象（topic / partition / key / value），收到："
                            + MockSupport.kindOf(value));
        }
        used = true;
        Map<String, Object> source = MockSupport.asMap(value, "ProducerRecord");
        topic = MockSupport.asString(source, "topic", null);
        if (topic == null || topic.trim().isEmpty()) {
            throw new IllegalArgumentException("Kafka ProducerRecord 缺少 topic（主题名必填）");
        }
        Type[] args = MockSupport.typeArgs(genericHint);
        Class<?> keyType = args.length >= 1 ? MockSupport.rawClass(args[0]) : Object.class;
        Class<?> valueType = args.length >= 2 ? MockSupport.rawClass(args[1]) : Object.class;
        Object key = source.get("key") == null ? null
                : context.convert(source.get("key"), keyType, args.length >= 1 ? args[0] : null);
        Object recordValue = source.get("value") == null ? null
                : context.convert(source.get("value"), valueType, args.length >= 2 ? args[1] : null);
        Object partition = source.get("partition");
        if (partition instanceof Number) {
            Constructor<?> ctor = findCtor(target, String.class, Integer.class, Object.class, Object.class);
            if (ctor != null) {
                ctor.setAccessible(true);
                return ctor.newInstance(topic, ((Number) partition).intValue(), key, recordValue);
            }
        }
        Constructor<?> ctor = findCtor(target, String.class, Object.class, Object.class);
        if (ctor == null) {
            throw new IllegalArgumentException(
                    "Kafka ProducerRecord 缺少可用构造 (String topic, Integer partition, K key, V value)");
        }
        ctor.setAccessible(true);
        return ctor.newInstance(topic, key, recordValue);
    }

    private static Constructor<?> findCtor(Class<?> type, Class<?>... params) {
        try {
            return type.getDeclaredConstructor(params);
        } catch (NoSuchMethodException e) {
            return null;
        }
    }

    @Override
    public Map<String, Object> report() {
        if (!used) {
            return null;
        }
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("adapter", ID);
        out.put("mock", false);
        out.put("topic", topic);
        out.put("note", "ProducerRecord 由参数 JSON 构造（真实实例；调用仅构造对象，不会发送消息）");
        return out;
    }
}
