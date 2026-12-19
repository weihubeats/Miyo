package io.miyo.agent.invoke.adapter;

import java.lang.reflect.InvocationHandler;
import java.lang.reflect.Method;
import java.lang.reflect.Type;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

/**
 * 自定义接口 Mock 适配器（兜底：任意接口类型）。
 *
 * 参数 JSON 必须显式声明 mock，避免误把普通对象当成接口实现：
 *   { "__mock": true,
 *     "returns": { "methodName": 返回值（按方法返回类型递归转换） },
 *     "throws":  { "methodName": "异常消息" } }
 *
 * 未配置的接口方法返回类型零值（void → null、boolean → false、数字 → 0、
 * String → ""、集合/Map → 空集合/空 Map、其余对象 → null）；调用记录写入
 * adapter_reports.calls，UI 标注 mock=true。
 */
public final class InterfaceMockAdapter implements ParamAdapter {

    public static final String ID = "interface_mock";

    private boolean used;
    private String interfaceName;
    private final List<String> calls = new ArrayList<String>();

    @Override
    public String id() {
        return ID;
    }

    @Override
    public boolean supports(Class<?> target, String typeName) {
        return target != null && target.isInterface();
    }

    @Override
    public Object build(final AdapterContext context, Object value, final Class<?> target,
                        Type genericHint) {
        if (!(value instanceof Map)) {
            throw new IllegalArgumentException(
                    "接口类型 " + target.getName() + " 无法自动构造：需要 Mock 配置 JSON 对象"
                            + "（{\"__mock\": true, \"returns\": {...}, \"throws\": {...}}），收到："
                            + MockSupport.kindOf(value));
        }
        Map<String, Object> config = MockSupport.asMap(value, "接口 Mock 配置");
        boolean explicitMock = MockSupport.asBoolean(config, "__mock", false);
        boolean hasBehavior = config.containsKey("returns") || config.containsKey("throws");
        if (!explicitMock && !hasBehavior) {
            throw new IllegalArgumentException(
                    "接口类型 " + target.getName() + " 的 Mock 配置必须显式包含 \"__mock\": true"
                            + "（可附带 returns / throws），避免把普通对象误当接口实现");
        }
        used = true;
        interfaceName = target.getName();
        final Map<String, Object> returns = MockSupport.asMap(config.get("returns"), "Mock returns");
        final Map<String, Object> throwsMap = MockSupport.asMap(config.get("throws"), "Mock throws");

        return MockSupport.proxy(target, new InvocationHandler() {
            @Override
            public Object invoke(Object proxy, Method method, Object[] args) {
                String name = method.getName();
                calls.add(name);
                if (throwsMap.containsKey(name)) {
                    Object msg = throwsMap.get(name);
                    throw new IllegalStateException(msg == null ? "Mock 异常：" + name : String.valueOf(msg));
                }
                if (returns.containsKey(name)) {
                    Object raw = returns.get(name);
                    Class<?> returnType = method.getReturnType();
                    if (returnType == void.class || returnType == Void.class) {
                        return null;
                    }
                    if (raw == null) {
                        if (returnType.isPrimitive()) {
                            throw new IllegalArgumentException(
                                    "Mock 方法 " + name + " 的返回类型是基本类型 " + returnType.getName()
                                            + "，不能返回 null");
                        }
                        return null;
                    }
                    return context.convert(raw, returnType, method.getGenericReturnType());
                }
                return MockSupport.defaultValue(method.getReturnType());
            }

            @Override
            public String toString() {
                return "MiyoMockProxy(" + target.getName() + ", mock=true)";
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
        out.put("interface", interfaceName);
        out.put("calls", new ArrayList<String>(calls));
        out.put("note", "接口 Mock：按 returns / throws 配置返回结果，未配置方法返回类型默认值；"
                + "不代表真实业务实现");
        return out;
    }
}
