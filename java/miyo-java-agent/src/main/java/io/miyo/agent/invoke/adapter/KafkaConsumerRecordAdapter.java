package io.miyo.agent.invoke.adapter;

import java.lang.reflect.Constructor;
import java.lang.reflect.Type;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Kafka ConsumerRecord 适配器（纯反射，不依赖 kafka-clients 编译期类）。
 *
 * 参数 JSON 结构（对象）：
 *   { "topic": "wallet-deposit", "partition": 0, "offset": 100,
 *     "key": "...", "value": { ... }, "headers": { "trace-id": "abc" } }
 *
 * key / value 按 ConsumerRecord&lt;K, V&gt; 的泛型实参递归转换（缺失则保留 JSON 原生形态）。
 * headers 为字符串键值对（UTF-8 字节写入 RecordHeaders；RecordHeaders 不可用时明确报错）。
 */
public final class KafkaConsumerRecordAdapter implements ParamAdapter {

    public static final String ID = "kafka_consumer_record";
    private static final String CONSUMER_RECORD =
            "org.apache.kafka.clients.consumer.ConsumerRecord";

    private boolean used;
    private String topic;
    private int partition;
    private long offset;

    @Override
    public String id() {
        return ID;
    }

    @Override
    public boolean supports(Class<?> target, String typeName) {
        if (typeName != null && typeName.equals(CONSUMER_RECORD)) {
            return true;
        }
        return target != null && CONSUMER_RECORD.equals(target.getName());
    }

    @Override
    public Object build(AdapterContext context, Object value, Class<?> target, Type genericHint)
            throws Exception {
        if (!(value instanceof Map)) {
            throw new IllegalArgumentException(
                    "Kafka ConsumerRecord 参数必须是 JSON 对象（包含 topic / partition / offset / key / value / headers），收到："
                            + MockSupport.kindOf(value));
        }
        used = true;
        Map<String, Object> source = MockSupport.asMap(value, "ConsumerRecord");
        topic = MockSupport.asString(source, "topic", null);
        if (topic == null || topic.trim().isEmpty()) {
            throw new IllegalArgumentException("Kafka ConsumerRecord 缺少 topic（主题名必填）");
        }
        partition = MockSupport.asInt(source, "partition", 0);
        offset = MockSupport.asLong(source, "offset", 0L);

        Type[] args = MockSupport.typeArgs(genericHint);
        Class<?> keyType = args.length >= 1 ? MockSupport.rawClass(args[0]) : Object.class;
        Class<?> valueType = args.length >= 2 ? MockSupport.rawClass(args[1]) : Object.class;
        Object key = source.containsKey("key") && source.get("key") != null
                ? context.convert(source.get("key"), keyType, args.length >= 1 ? args[0] : null)
                : null;
        Object recordValue = source.containsKey("value") && source.get("value") != null
                ? context.convert(source.get("value"), valueType, args.length >= 2 ? args[1] : null)
                : null;

        Object headers = null;
        if (source.containsKey("headers") && source.get("headers") != null) {
            headers = buildHeaders(target, source.get("headers"));
        }

        if (headers != null) {
            Object record = newWithHeaders(target, topic, partition, offset, key, recordValue, headers);
            if (record != null) {
                return record;
            }
            throw new IllegalArgumentException(
                    "当前 Kafka 版本的 ConsumerRecord 不支持带 Headers 的构造"
                            + "（未找到 (String,int,long,K,V,Headers) 或含 Headers 的完整构造），"
                            + "请移除 headers 字段或改用 key/value 承载元数据");
        }
        Constructor<?> ctor = findCtor(target, String.class, int.class, long.class,
                Object.class, Object.class);
        if (ctor == null) {
            throw new IllegalArgumentException(
                    "Kafka ConsumerRecord 缺少可用构造 (String topic, int partition, long offset, K key, V value)");
        }
        ctor.setAccessible(true);
        return ctor.newInstance(topic, partition, offset, key, recordValue);
    }

    /**
     * 带 Headers 构造 ConsumerRecord（跨版本兼容）：
     * - 旧版本：{@code (String, int, long, K, V, Headers)}；
     * - Kafka 3.x：{@code (String, int, long, long timestamp, TimestampType, Long checksum,
     *   int serializedKeySize, int serializedValueSize, K key, V value, Headers)}（或末尾多
     *   一个 Optional&lt;Integer&gt; leaderEpoch 的 12 参版本）。
     */
    private static Object newWithHeaders(Class<?> target, String topic, int partition,
                                         long offset, Object key, Object value,
                                         Object headers) throws Exception {
        Constructor<?>[] ctors = target.getDeclaredConstructors();
        for (Constructor<?> ctor : ctors) {
            Class<?>[] types = ctor.getParameterTypes();
            if (types.length == 6
                    && types[0] == String.class && types[1] == int.class
                    && types[2] == long.class && isHeadersParam(types[5], headers)) {
                ctor.setAccessible(true);
                return ctor.newInstance(topic, partition, offset, key, value, headers);
            }
        }
        for (Constructor<?> ctor : ctors) {
            Class<?>[] types = ctor.getParameterTypes();
            if ((types.length == 11 || types.length == 12)
                    && types[0] == String.class && types[1] == int.class
                    && types[2] == long.class && types[3] == long.class
                    && types[4].getSimpleName().equals("TimestampType")
                    && isHeadersParam(types[types.length - (types.length == 12 ? 2 : 1)], headers)) {
                Object timestampType = timestampType(types[4]);
                ctor.setAccessible(true);
                Object[] args = new Object[types.length];
                args[0] = topic;
                args[1] = partition;
                args[2] = offset;
                args[3] = 0L;
                args[4] = timestampType;
                args[5] = null; // checksum
                args[6] = -1; // serializedKeySize
                args[7] = -1; // serializedValueSize
                args[8] = key;
                args[9] = value;
                if (types.length == 11) {
                    args[10] = headers;
                } else {
                    // 12 参：Headers, Optional<Integer> leaderEpoch
                    args[10] = headers;
                    args[11] = java.util.Optional.empty();
                }
                return ctor.newInstance(args);
            }
        }
        return null;
    }

    private static boolean isHeadersParam(Class<?> type, Object headers) {
        return type.isInstance(headers)
                || (type.isInterface() && type.getName().endsWith(".header.Headers"));
    }

    private static Object timestampType(Class<?> type) {
        @SuppressWarnings({"unchecked", "rawtypes"})
        Object value = Enum.valueOf((Class<? extends Enum>) type, "CREATE_TIME");
        return value;
    }

    /** 构造 RecordHeaders 并写入 header（字符串 → UTF-8 字节）。 */
    private static Object buildHeaders(Class<?> recordClass, Object rawHeaders) throws Exception {
        if (!(rawHeaders instanceof Map)) {
            throw new IllegalArgumentException("ConsumerRecord.headers 必须是 JSON 对象（键值对）");
        }
        Class<?> headersClass = null;
        ClassLoader loader = recordClass.getClassLoader();
        try {
            headersClass = Class.forName("org.apache.kafka.common.header.internals.RecordHeaders",
                    true, loader != null ? loader : KafkaConsumerRecordAdapter.class.getClassLoader());
        } catch (ClassNotFoundException e) {
            throw new IllegalArgumentException(
                    "Kafka RecordHeaders 类不可用，无法构造 headers：" + e.getMessage());
        }
        Constructor<?> ctor = headersClass.getDeclaredConstructor();
        ctor.setAccessible(true);
        Object headers = ctor.newInstance();
        java.lang.reflect.Method add = headersClass.getMethod("add", String.class, byte[].class);
        for (Map.Entry<?, ?> entry : ((Map<?, ?>) rawHeaders).entrySet()) {
            String key = String.valueOf(entry.getKey());
            Object val = entry.getValue();
            byte[] bytes = val == null ? new byte[0]
                    : String.valueOf(val).getBytes(java.nio.charset.StandardCharsets.UTF_8);
            add.invoke(headers, key, bytes);
        }
        return headers;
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
        out.put("partition", partition);
        out.put("offset", offset);
        out.put("note", "ConsumerRecord 由参数 JSON 构造（真实 Kafka ConsumerRecord 实例）");
        return out;
    }
}
