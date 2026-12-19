package io.miyo.agent.invoke.adapter;

import java.io.PrintWriter;
import java.io.StringWriter;
import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;

/**
 * Servlet 响应 Mock 适配器（HttpServletResponse / ServletResponse）。
 *
 * 捕获 setStatus / setHeader / addHeader / getWriter 写入的内容，执行后写入
 * adapter_reports 供 UI 展示（状态码 / 响应头 / 响应体）。getOutputStream()
 * 明确不支持（ServletOutputStream 为抽象类，动态代理无法实现）——抛带说明的
 * UnsupportedOperationException，请使用 getWriter()。
 */
public final class ServletResponseAdapter implements ParamAdapter {

    public static final String ID = "servlet_response";

    private boolean used;
    private int status = 200;
    private String contentType;
    private String characterEncoding = "UTF-8";
    private boolean committed;
    private boolean writerUsed;
    private final Map<String, List<String>> headers = new LinkedHashMap<String, List<String>>();
    private StringWriter buffer = new StringWriter();
    private PrintWriter writer;

    @Override
    public String id() {
        return ID;
    }

    @Override
    public boolean supports(Class<?> target, String typeName) {
        String name = typeName != null ? typeName : (target != null ? target.getName() : "");
        return name.equals("javax.servlet.http.HttpServletResponse")
                || name.equals("jakarta.servlet.http.HttpServletResponse")
                || name.equals("javax.servlet.ServletResponse")
                || name.equals("jakarta.servlet.ServletResponse");
    }

    @Override
    public Object build(AdapterContext context, Object value, Class<?> target,
                        java.lang.reflect.Type genericHint) {
        used = true;
        final Map<String, Object> config = MockSupport.asMap(value, "HttpServletResponse Mock 配置");
        status = MockSupport.asInt(config, "status", 200);
        contentType = MockSupport.asString(config, "contentType", null);
        characterEncoding = MockSupport.asString(config, "characterEncoding", "UTF-8");
        buffer = new StringWriter();
        writer = new PrintWriter(buffer);
        Object configuredHeaders = config.get("headers");
        if (configuredHeaders instanceof Map) {
            for (Map.Entry<?, ?> entry : ((Map<?, ?>) configuredHeaders).entrySet()) {
                addHeader(String.valueOf(entry.getKey()), String.valueOf(entry.getValue()));
            }
        }
        return MockSupport.proxy(target, new InvocationHandler() {
            @Override
            public Object invoke(Object proxy, Method m, Object[] args) {
                String name = m.getName();
                switch (name) {
                    case "setStatus":
                        status = ((Number) args[0]).intValue();
                        return null;
                    case "getStatus":
                        return status;
                    case "sendError":
                        status = args.length > 0 ? ((Number) args[0]).intValue() : 500;
                        if (args.length > 1 && args[1] != null) {
                            buffer.getBuffer().setLength(0);
                            writer.print(String.valueOf(args[1]));
                        }
                        committed = true;
                        return null;
                    case "sendRedirect":
                        status = 302;
                        addHeader("Location", String.valueOf(args[0]));
                        committed = true;
                        return null;
                    case "setContentType":
                        contentType = args[0] == null ? null : String.valueOf(args[0]);
                        return null;
                    case "getContentType":
                        return contentType;
                    case "setCharacterEncoding":
                        characterEncoding = args[0] == null ? null : String.valueOf(args[0]);
                        return null;
                    case "getCharacterEncoding":
                        return characterEncoding;
                    case "setHeader":
                        headers.put(lower(String.valueOf(args[0])), single(String.valueOf(args[1])));
                        return null;
                    case "addHeader": {
                        String key = lower(String.valueOf(args[0]));
                        List<String> values = headers.get(key);
                        if (values == null) {
                            values = new ArrayList<String>();
                            headers.put(key, values);
                        }
                        values.add(String.valueOf(args[1]));
                        return null;
                    }
                    case "setIntHeader":
                        headers.put(lower(String.valueOf(args[0])), single(String.valueOf(args[1])));
                        return null;
                    case "addIntHeader": {
                        String key = lower(String.valueOf(args[0]));
                        List<String> values = headers.get(key);
                        if (values == null) {
                            values = new ArrayList<String>();
                            headers.put(key, values);
                        }
                        values.add(String.valueOf(args[1]));
                        return null;
                    }
                    case "containsHeader":
                        return headers.containsKey(lower(String.valueOf(args[0])));
                    case "getHeader": {
                        List<String> values = headers.get(lower(String.valueOf(args[0])));
                        return values == null || values.isEmpty() ? null : values.get(0);
                    }
                    case "getHeaders": {
                        List<String> values = headers.get(lower(String.valueOf(args[0])));
                        return java.util.Collections.enumeration(
                                values == null ? new ArrayList<String>() : values);
                    }
                    case "getHeaderNames":
                        return java.util.Collections.enumeration(
                                new ArrayList<String>(headers.keySet()));
                    case "setContentLength":
                    case "setContentLengthLong":
                    case "setBufferSize":
                    case "setLocale":
                        return null;
                    case "getBufferSize":
                        return 0;
                    case "getLocale":
                        return Locale.getDefault();
                    case "flushBuffer":
                        writer.flush();
                        committed = true;
                        return null;
                    case "isCommitted":
                        return committed;
                    case "resetBuffer":
                        buffer.getBuffer().setLength(0);
                        return null;
                    case "reset":
                        buffer.getBuffer().setLength(0);
                        headers.clear();
                        status = 200;
                        return null;
                    case "getWriter":
                        writerUsed = true;
                        return writer;
                    case "getOutputStream":
                        throw new UnsupportedOperationException(
                                "Mock HttpServletResponse 不支持 getOutputStream()"
                                        + "（ServletOutputStream 为抽象类，动态代理无法实现）；请改用 getWriter()");
                    case "encodeURL":
                    case "encodeRedirectURL":
                        return String.valueOf(args[0]);
                    default:
                        return MockSupport.defaultValue(m.getReturnType());
                }
            }

            @Override
            public String toString() {
                return "MiyoMockHttpServletResponse(status=" + status + ", mock=true)";
            }
        });
    }

    private static List<String> single(String value) {
        List<String> list = new ArrayList<String>();
        list.add(value);
        return list;
    }

    private void addHeader(String key, String value) {
        String lowerKey = lower(key);
        List<String> values = headers.get(lowerKey);
        if (values == null) {
            values = new ArrayList<String>();
            headers.put(lowerKey, values);
        }
        values.add(value);
    }

    private static String lower(String s) {
        return s == null ? "" : s.toLowerCase(Locale.ROOT);
    }

    @Override
    public Map<String, Object> report() {
        if (!used) {
            return null;
        }
        if (writer != null) {
            writer.flush();
        }
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("adapter", ID);
        out.put("mock", true);
        out.put("status", status);
        out.put("content_type", contentType);
        out.put("headers", new LinkedHashMap<String, List<String>>(headers));
        out.put("body", buffer.toString());
        out.put("writer_used", writerUsed);
        out.put("committed", committed);
        out.put("note", "Mock HttpServletResponse：捕获状态码 / 响应头 / 响应体，不代表真实 Servlet 响应");
        return out;
    }

    @Override
    public void cleanup() {
        if (writer != null) {
            writer.flush();
        }
    }
}
