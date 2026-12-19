package io.miyo.agent.invoke.adapter;

import java.lang.reflect.Constructor;
import java.lang.reflect.Type;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * Spring Messaging Message / GenericMessage 适配器（纯反射）。
 *
 * JSON：{ "payload": ..., "headers": { "kafka_receivedTopic": "..." } }
 */
public final class SpringMessageAdapter implements ParamAdapter {

    public static final String ID = "spring_message";
    private static final String GENERIC_MESSAGE =
            "org.springframework.messaging.support.GenericMessage";

    private boolean used;
    private String payloadType;

    @Override
    public String id() {
        return ID;
    }

    @Override
    public boolean supports(Class<?> target, String typeName) {
        String name = typeName != null ? typeName : (target != null ? target.getName() : "");
        return name.equals(GENERIC_MESSAGE)
                || name.equals("org.springframework.messaging.Message");
    }

    @Override
    public Object build(AdapterContext context, Object value, Class<?> target, Type genericHint)
            throws Exception {
        if (!(value instanceof Map)) {
            throw new IllegalArgumentException(
                    "Spring Message 参数必须是 JSON 对象（payload / headers），收到："
                            + MockSupport.kindOf(value));
        }
        used = true;
        Map<String, Object> source = MockSupport.asMap(value, "Message");
        ClassLoader loader = target.getClassLoader();
        Class<?> messageClass = target;
        if (!GENERIC_MESSAGE.equals(target.getName())) {
            try {
                messageClass = Class.forName(GENERIC_MESSAGE, true,
                        loader != null ? loader : SpringMessageAdapter.class.getClassLoader());
            } catch (ClassNotFoundException e) {
                throw new IllegalArgumentException(
                        "Spring GenericMessage 类不可用，无法构造 Message 参数：" + e.getMessage());
            }
        }
        Type[] args = MockSupport.typeArgs(genericHint);
        Class<?> payloadClass = args.length >= 1 ? MockSupport.rawClass(args[0]) : Object.class;
        Object payload = source.get("payload") == null ? null
                : context.convert(source.get("payload"), payloadClass,
                        args.length >= 1 ? args[0] : null);
        payloadType = payload == null ? null : payload.getClass().getName();
        Object headers = source.get("headers");
        if (headers instanceof Map && !((Map<?, ?>) headers).isEmpty()) {
            Map<String, Object> headerMap = new LinkedHashMap<String, Object>();
            for (Map.Entry<?, ?> entry : ((Map<?, ?>) headers).entrySet()) {
                headerMap.put(String.valueOf(entry.getKey()), entry.getValue());
            }
            Constructor<?> withHeaders = findCtor(messageClass, Object.class, Map.class);
            if (withHeaders != null) {
                withHeaders.setAccessible(true);
                return withHeaders.newInstance(payload, headerMap);
            }
            throw new IllegalArgumentException(
                    "当前 Spring 版本的 GenericMessage 缺少 (payload, Map headers) 构造，无法注入 headers");
        }
        Constructor<?> ctor = findCtor(messageClass, Object.class);
        if (ctor == null) {
            throw new IllegalArgumentException(
                    "Spring GenericMessage 缺少 (payload) 构造，无法构造 Message 参数");
        }
        ctor.setAccessible(true);
        return ctor.newInstance(payload);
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
        out.put("payload_type", payloadType);
        out.put("note", "GenericMessage 由参数 JSON 构造（真实 Message 实例，不连接 Broker）");
        return out;
    }
}
