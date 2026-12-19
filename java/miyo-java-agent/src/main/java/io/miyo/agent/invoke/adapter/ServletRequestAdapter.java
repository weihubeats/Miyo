package io.miyo.agent.invoke.adapter;

import java.io.BufferedReader;
import java.io.StringReader;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Enumeration;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/**
 * Servlet 请求上下文 Mock 适配器（HttpServletRequest / ServletRequest）。
 *
 * 纯反射 + JDK 动态代理实现（不编译期依赖 Servlet API，兼容 javax / jakarta 两套包名）。
 * 可配置 JSON（均可省略）：
 *   { "method": "POST", "uri": "/api/orders", "queryString": "a=1",
 *     "headers": { "Content-Type": "application/json" }, "parameters": { "a": "1" },
 *     "body": "{...}", "attributes": { "k": "v" },
 *     "session": { "id": "s-1", "attributes": { ... } },
 *     "contextPath": "", "remoteAddr": "127.0.0.1", "serverName": "localhost", "serverPort": 8080 }
 *
 * 明确限制：getInputStream() 无法用动态代理实现（ServletInputStream 是抽象类），
 * 调用会抛出带说明的 UnsupportedOperationException；请使用 getReader() 读取 body。
 */
public final class ServletRequestAdapter implements ParamAdapter {

    public static final String ID = "servlet_request";

    private boolean used;
    private String method;
    private String uri;
    private String body;
    private ServletSessionAdapter sessionAdapter;

    @Override
    public String id() {
        return ID;
    }

    @Override
    public boolean supports(Class<?> target, String typeName) {
        String name = typeName != null ? typeName : (target != null ? target.getName() : "");
        return name.equals("javax.servlet.http.HttpServletRequest")
                || name.equals("jakarta.servlet.http.HttpServletRequest")
                || name.equals("javax.servlet.ServletRequest")
                || name.equals("jakarta.servlet.ServletRequest");
    }

    @Override
    public Object build(AdapterContext context, Object value, Class<?> target,
                        java.lang.reflect.Type genericHint) {
        used = true;
        final Map<String, Object> config = MockSupport.asMap(value, "HttpServletRequest Mock 配置");
        method = MockSupport.asString(config, "method", "GET").toUpperCase(Locale.ROOT);
        uri = MockSupport.asString(config, "uri",
                MockSupport.asString(config, "requestURI", "/miyo/mock"));
        body = MockSupport.asString(config, "body", "");
        final String queryString = MockSupport.asString(config, "queryString", "");
        final String contextPath = MockSupport.asString(config, "contextPath", "");
        final String servletPath = MockSupport.asString(config, "servletPath", uri);
        final String contentType = MockSupport.asString(config, "contentType",
                config.containsKey("headers") ? headerValue(config.get("headers"), "content-type") : null);
        final String characterEncoding = MockSupport.asString(config, "characterEncoding", "UTF-8");
        final String scheme = MockSupport.asString(config, "scheme", "http");
        final String serverName = MockSupport.asString(config, "serverName", "localhost");
        final int serverPort = MockSupport.asInt(config, "serverPort", 8080);
        final String remoteAddr = MockSupport.asString(config, "remoteAddr", "127.0.0.1");
        final String remoteHost = MockSupport.asString(config, "remoteHost", remoteAddr);
        final Map<String, String> headers = lowerCaseHeaders(config.get("headers"));
        final Map<String, List<String>> parameters = stringListMap(config.get("parameters"));
        final Map<String, Object> attributes = stringObjectMap(config.get("attributes"));
        final Object sessionConfig = config.get("session");
        final Object session = buildSession(target, sessionConfig);

        return MockSupport.proxy(target, new InvocationHandler() {
            @Override
            public Object invoke(Object proxy, Method m, Object[] args) {
                String name = m.getName();
                switch (name) {
                    case "getMethod":
                        return method;
                    case "getRequestURI":
                        return uri;
                    case "getRequestURL":
                        return new StringBuffer(scheme + "://" + serverName + ":" + serverPort + uri);
                    case "getQueryString":
                        return queryString.isEmpty() ? null : queryString;
                    case "getContextPath":
                        return contextPath;
                    case "getServletPath":
                        return servletPath;
                    case "getPathInfo":
                        return null;
                    case "getContentType":
                        return contentType;
                    case "getCharacterEncoding":
                        return characterEncoding;
                    case "setCharacterEncoding":
                        return null;
                    case "getContentLength":
                        return body.getBytes(java.nio.charset.StandardCharsets.UTF_8).length;
                    case "getContentLengthLong":
                        return (long) body.getBytes(java.nio.charset.StandardCharsets.UTF_8).length;
                    case "getHeader":
                        return headers.get(lower(String.valueOf(args[0])));
                    case "getHeaders": {
                        String key = lower(String.valueOf(args[0]));
                        List<String> values = new ArrayList<String>();
                        String raw = headers.get(key);
                        if (raw != null) {
                            values.add(raw);
                        }
                        return Collections.enumeration(values);
                    }
                    case "getHeaderNames":
                        return Collections.enumeration(headers.keySet());
                    case "getIntHeader": {
                        String raw = headers.get(lower(String.valueOf(args[0])));
                        return raw == null ? -1 : Integer.parseInt(raw.trim());
                    }
                    case "getDateHeader":
                        return -1L;
                    case "getParameter": {
                        List<String> vals = parameters.get(String.valueOf(args[0]));
                        return vals == null || vals.isEmpty() ? null : vals.get(0);
                    }
                    case "getParameterValues": {
                        List<String> vals = parameters.get(String.valueOf(args[0]));
                        return vals == null ? null : vals.toArray(new String[0]);
                    }
                    case "getParameterMap": {
                        Map<String, String[]> out = new LinkedHashMap<String, String[]>();
                        for (Map.Entry<String, List<String>> e : parameters.entrySet()) {
                            out.put(e.getKey(), e.getValue().toArray(new String[0]));
                        }
                        return out;
                    }
                    case "getParameterNames":
                        return Collections.enumeration(parameters.keySet());
                    case "getReader":
                        return new BufferedReader(new StringReader(body));
                    case "getInputStream":
                        throw new UnsupportedOperationException(
                                "Mock HttpServletRequest 不支持 getInputStream()（ServletInputStream 为抽象类，"
                                        + "动态代理无法实现）；请改用 getReader() 或 getParameter() 读取请求内容");
                    case "getAttribute":
                        return attributes.get(String.valueOf(args[0]));
                    case "setAttribute":
                        attributes.put(String.valueOf(args[0]), args[1]);
                        return null;
                    case "removeAttribute":
                        attributes.remove(String.valueOf(args[0]));
                        return null;
                    case "getAttributeNames":
                        return Collections.enumeration(new ArrayList<String>(attributes.keySet()));
                    case "getSession":
                        return session;
                    case "getCookies":
                        return null;
                    case "getLocale":
                        return Locale.getDefault();
                    case "getLocales":
                        return Collections.enumeration(Collections.singletonList(Locale.getDefault()));
                    case "getScheme":
                        return scheme;
                    case "getServerName":
                        return serverName;
                    case "getServerPort":
                        return serverPort;
                    case "getRemoteAddr":
                        return remoteAddr;
                    case "getRemoteHost":
                        return remoteHost;
                    case "getRemotePort":
                        return 0;
                    case "getLocalAddr":
                        return "127.0.0.1";
                    case "getLocalName":
                        return serverName;
                    case "getLocalPort":
                        return serverPort;
                    case "isSecure":
                        return "https".equalsIgnoreCase(scheme);
                    case "getProtocol":
                        return "HTTP/1.1";
                    case "getAuthType":
                    case "getRemoteUser":
                    case "getUserPrincipal":
                    case "getRequestDispatcher":
                    case "getServletContext":
                        return null;
                    case "isUserInRole":
                        return false;
                    case "isRequestedSessionIdValid":
                        return false;
                    case "getRequestedSessionId":
                        return null;
                    default:
                        return MockSupport.defaultValue(m.getReturnType());
                }
            }

            @Override
            public String toString() {
                return "MiyoMockHttpServletRequest(" + method + " " + uri + ", mock=true)";
            }
        });
    }

    /** 构造会话 Mock（配置缺失时按默认会话）。 */
    private Object buildSession(Class<?> requestType, Object sessionConfig) {
        String pkg = requestType.getName().startsWith("jakarta.") ? "jakarta.servlet.http.HttpSession"
                : "javax.servlet.http.HttpSession";
        Class<?> sessionClass;
        try {
            ClassLoader loader = requestType.getClassLoader();
            sessionClass = Class.forName(pkg, false,
                    loader != null ? loader : ServletRequestAdapter.class.getClassLoader());
        } catch (ClassNotFoundException e) {
            return null;
        }
        Map<String, Object> cfg = sessionConfig == null
                ? new LinkedHashMap<String, Object>()
                : MockSupport.asMap(sessionConfig, "session");
        ServletSessionAdapter adapter = new ServletSessionAdapter();
        sessionAdapter = adapter;
        return adapter.build(null, cfg, sessionClass, null);
    }

    private static Map<String, String> lowerCaseHeaders(Object raw) {
        Map<String, String> out = new LinkedHashMap<String, String>();
        if (!(raw instanceof Map)) {
            return out;
        }
        for (Map.Entry<?, ?> entry : ((Map<?, ?>) raw).entrySet()) {
            out.put(lower(String.valueOf(entry.getKey())),
                    entry.getValue() == null ? null : String.valueOf(entry.getValue()));
        }
        return out;
    }

    private static String headerValue(Object raw, String key) {
        return lowerCaseHeaders(raw).get(key);
    }

    private static Map<String, List<String>> stringListMap(Object raw) {
        Map<String, List<String>> out = new LinkedHashMap<String, List<String>>();
        if (!(raw instanceof Map)) {
            return out;
        }
        for (Map.Entry<?, ?> entry : ((Map<?, ?>) raw).entrySet()) {
            List<String> values = new ArrayList<String>();
            Object v = entry.getValue();
            if (v instanceof List) {
                for (Object item : (List<?>) v) {
                    values.add(String.valueOf(item));
                }
            } else if (v != null) {
                values.add(String.valueOf(v));
            }
            out.put(String.valueOf(entry.getKey()), values);
        }
        return out;
    }

    private static Map<String, Object> stringObjectMap(Object raw) {
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        if (raw instanceof Map) {
            for (Map.Entry<?, ?> entry : ((Map<?, ?>) raw).entrySet()) {
                out.put(String.valueOf(entry.getKey()), entry.getValue());
            }
        }
        return out;
    }

    private static String lower(String s) {
        return s == null ? "" : s.toLowerCase(Locale.ROOT);
    }

    @Override
    public Map<String, Object> report() {
        if (!used) {
            return null;
        }
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("adapter", ID);
        out.put("mock", true);
        out.put("method", method);
        out.put("uri", uri);
        out.put("body_length", body.length());
        if (sessionAdapter != null) {
            Map<String, Object> sessionReport = sessionAdapter.report();
            if (sessionReport != null) {
                out.put("session", sessionReport);
            }
        }
        out.put("note", "Mock HttpServletRequest：仅提供配置的请求信息，不代表真实 Servlet 容器请求上下文");
        return out;
    }
}
