package io.miyo.agent.invoke.adapter;

import java.lang.reflect.Array;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.ParameterizedType;
import java.lang.reflect.Proxy;
import java.lang.reflect.Type;
import java.lang.reflect.WildcardType;
import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;

/**
 * 适配器公共工具：JSON 取值、代理构造、默认返回值、泛型解析。
 *
 * 纯 JDK 反射实现，不编译期依赖 Kafka / Servlet / Spring —— 目标应用（尤其
 * Spring Boot fat-jar）的业务类由应用 ClassLoader 加载，agent 类加载器看不到，
 * 只能围绕「目标 Class 对象」反射操作。
 */
final class MockSupport {

    private MockSupport() {
    }

    static Map<String, Object> asMap(Object value, String what) {
        if (value == null) {
            return new LinkedHashMap<String, Object>();
        }
        if (!(value instanceof Map)) {
            throw new IllegalArgumentException(what + " 必须是 JSON 对象，收到：" + kindOf(value));
        }
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        for (Map.Entry<?, ?> entry : ((Map<?, ?>) value).entrySet()) {
            out.put(String.valueOf(entry.getKey()), entry.getValue());
        }
        return out;
    }

    static String asString(Map<String, Object> map, String key, String fallback) {
        Object v = map.get(key);
        return v == null ? fallback : String.valueOf(v);
    }

    static int asInt(Map<String, Object> map, String key, int fallback) {
        Object v = map.get(key);
        if (v instanceof Number) {
            return ((Number) v).intValue();
        }
        if (v instanceof String) {
            try {
                return Integer.parseInt(((String) v).trim());
            } catch (NumberFormatException ignored) {
                // fallthrough
            }
        }
        return fallback;
    }

    static long asLong(Map<String, Object> map, String key, long fallback) {
        Object v = map.get(key);
        if (v instanceof Number) {
            return ((Number) v).longValue();
        }
        if (v instanceof String) {
            try {
                return Long.parseLong(((String) v).trim());
            } catch (NumberFormatException ignored) {
                // fallthrough
            }
        }
        return fallback;
    }

    static boolean asBoolean(Map<String, Object> map, String key, boolean fallback) {
        Object v = map.get(key);
        if (v instanceof Boolean) {
            return (Boolean) v;
        }
        if (v instanceof String) {
            return "true".equalsIgnoreCase(((String) v).trim());
        }
        return fallback;
    }

    /** 代理的默认返回值（按返回类型给零值 / 空集合 / 空串 / null）。 */
    static Object defaultValue(Class<?> type) {
        if (type == void.class || type == Void.class) {
            return null;
        }
        if (type == boolean.class || type == Boolean.class) {
            return Boolean.FALSE;
        }
        if (type == byte.class || type == Byte.class) {
            return (byte) 0;
        }
        if (type == short.class || type == Short.class) {
            return (short) 0;
        }
        if (type == int.class || type == Integer.class) {
            return 0;
        }
        if (type == long.class || type == Long.class) {
            return 0L;
        }
        if (type == float.class || type == Float.class) {
            return 0f;
        }
        if (type == double.class || type == Double.class) {
            return 0d;
        }
        if (type == char.class || type == Character.class) {
            return '\0';
        }
        if (type == String.class || type == CharSequence.class) {
            return "";
        }
        if (type.isArray()) {
            return Array.newInstance(type.getComponentType(), 0);
        }
        if (List.class.isAssignableFrom(type) || Collection.class.isAssignableFrom(type)) {
            return new ArrayList<Object>();
        }
        if (SetLike.isSet(type)) {
            return new LinkedHashSet<Object>();
        }
        if (Map.class.isAssignableFrom(type)) {
            return new LinkedHashMap<Object, Object>();
        }
        return null;
    }

    /** 小工具：Set 判定（避免与 java.util.Set 导入歧义，纯可读性）。 */
    static final class SetLike {
        static boolean isSet(Class<?> type) {
            return java.util.Set.class.isAssignableFrom(type);
        }
    }

    /** 构造 JDK 动态代理（接口 Mock）。 */
    static Object proxy(Class<?> iface, final InvocationHandler handler) {
        ClassLoader loader = iface.getClassLoader();
        if (loader == null) {
            loader = MockSupport.class.getClassLoader();
        }
        return Proxy.newProxyInstance(loader, new Class<?>[]{iface}, new InvocationHandler() {
            @Override
            public Object invoke(Object proxy, Method method, Object[] args) throws Throwable {
                if (method.getDeclaringClass() == Object.class) {
                    String name = method.getName();
                    if ("toString".equals(name)) {
                        return handler.toString();
                    }
                    if ("hashCode".equals(name)) {
                        return System.identityHashCode(proxy);
                    }
                    if ("equals".equals(name)) {
                        return proxy == (args == null ? null : args[0]);
                    }
                }
                return handler.invoke(proxy, method, args);
            }
        });
    }

    static Type[] typeArgs(Type generic) {
        if (generic instanceof ParameterizedType) {
            return ((ParameterizedType) generic).getActualTypeArguments();
        }
        return new Type[0];
    }

    /** 泛型 Type → 原始 Class（通配符取上界；类型变量退化为 Object）。 */
    static Class<?> rawClass(Type type) {
        if (type instanceof Class) {
            return (Class<?>) type;
        }
        if (type instanceof ParameterizedType) {
            Type raw = ((ParameterizedType) type).getRawType();
            return raw instanceof Class ? (Class<?>) raw : Object.class;
        }
        if (type instanceof WildcardType) {
            Type[] upper = ((WildcardType) type).getUpperBounds();
            if (upper.length > 0) {
                return rawClass(upper[0]);
            }
            return Object.class;
        }
        return Object.class;
    }

    static String kindOf(Object value) {
        if (value == null) {
            return "null";
        }
        if (value instanceof Map) {
            return "object";
        }
        if (value instanceof List) {
            return "array";
        }
        if (value instanceof String) {
            return "string";
        }
        if (value instanceof Number) {
            return "number";
        }
        if (value instanceof Boolean) {
            return "boolean";
        }
        return value.getClass().getName();
    }

    static String simpleName(String fqcn) {
        int dot = fqcn.lastIndexOf('.');
        return dot >= 0 ? fqcn.substring(dot + 1) : fqcn;
    }
}
