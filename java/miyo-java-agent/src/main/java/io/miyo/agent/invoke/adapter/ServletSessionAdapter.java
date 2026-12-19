package io.miyo.agent.invoke.adapter;

import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * HttpSession Mock 适配器（javax / jakarta 通用，纯动态代理）。
 */
public final class ServletSessionAdapter implements ParamAdapter {

    public static final String ID = "servlet_session";

    private boolean used;
    private boolean invalidated;
    private final Map<String, Object> attributes = new LinkedHashMap<String, Object>();
    private String id = "miyo-mock-session";
    private boolean isNew = true;

    @Override
    public String id() {
        return ID;
    }

    @Override
    public boolean supports(Class<?> target, String typeName) {
        String name = typeName != null ? typeName : (target != null ? target.getName() : "");
        return name.equals("javax.servlet.http.HttpSession")
                || name.equals("jakarta.servlet.http.HttpSession");
    }

    @Override
    public Object build(AdapterContext context, Object value, Class<?> target,
                        java.lang.reflect.Type genericHint) {
        used = true;
        Map<String, Object> config = MockSupport.asMap(value, "HttpSession Mock 配置");
        id = MockSupport.asString(config, "id", "miyo-mock-session");
        isNew = MockSupport.asBoolean(config, "new", true);
        Object attrs = config.get("attributes");
        if (attrs instanceof Map) {
            for (Map.Entry<?, ?> entry : ((Map<?, ?>) attrs).entrySet()) {
                attributes.put(String.valueOf(entry.getKey()), entry.getValue());
            }
        }
        final long now = System.currentTimeMillis();
        return MockSupport.proxy(target, new InvocationHandler() {
            @Override
            public Object invoke(Object proxy, Method m, Object[] args) {
                String name = m.getName();
                switch (name) {
                    case "getId":
                        return id;
                    case "getAttribute":
                        return attributes.get(String.valueOf(args[0]));
                    case "setAttribute":
                        attributes.put(String.valueOf(args[0]), args[1]);
                        return null;
                    case "removeAttribute":
                        attributes.remove(String.valueOf(args[0]));
                        return null;
                    case "getAttributeNames":
                        return java.util.Collections.enumeration(
                                new java.util.ArrayList<String>(attributes.keySet()));
                    case "getValue":
                        return attributes.get(String.valueOf(args[0]));
                    case "putValue":
                        attributes.put(String.valueOf(args[0]), args[1]);
                        return null;
                    case "removeValue":
                        attributes.remove(String.valueOf(args[0]));
                        return null;
                    case "getValueNames":
                        return attributes.keySet().toArray(new String[0]);
                    case "invalidate":
                        invalidated = true;
                        attributes.clear();
                        return null;
                    case "isNew":
                        return isNew;
                    case "getCreationTime":
                    case "getLastAccessedTime":
                        return now;
                    case "getMaxInactiveInterval":
                        return 1800;
                    case "setMaxInactiveInterval":
                        return null;
                    default:
                        return MockSupport.defaultValue(m.getReturnType());
                }
            }

            @Override
            public String toString() {
                return "MiyoMockHttpSession(" + id + ", mock=true)";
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
        out.put("session_id", id);
        out.put("invalidated", invalidated);
        out.put("attributes", new LinkedHashMap<String, Object>(attributes));
        out.put("note", "Mock HttpSession：仅内存记录属性，不代表真实会话");
        return out;
    }
}
