package io.miyo.agent.invoke;

import java.lang.reflect.Constructor;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Modifier;
import java.lang.reflect.Parameter;
import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

import io.miyo.agent.invoke.adapter.AdapterSession;
import io.miyo.agent.ipc.IpcException;
import io.miyo.agent.ipc.Protocol;

/**
 * 实例解析：方法调用的目标实例从哪来。
 *
 * 零侵入模型下没有「显式注册的实例供给器」，可选来源：
 * 1. static：无需实例；
 * 2. bean：Spring 容器按 Bean 名 / 类型取单例（Spring 可用时）；
 * 3. new：通过构造器创建临时实例——默认无参构造；也支持用户显式提供
 *    构造参数（{@link ConstructorPlan}：按参数表 / 参数个数选择构造器并转换），
 *    会执行构造器——副作用风险，必须用户确认。
 *
 * 不可解析的诚实报错：没有实例来源时说明原因与可用构造器，不造假实例。
 */
public final class InstanceResolver {

    /** 解析请求（IPC invoke.params.instance）。 */
    public static final String KIND_STATIC = "static";
    public static final String KIND_BEAN = "bean";
    public static final String KIND_NEW = "new";

    /**
     * 构造器调用计划（instance.constructor_args / constructor_param_types）。
     * 两个字段都为 null 表示「未指定构造参数」——沿用无参构造路径。
     */
    public static final class ConstructorPlan {
        /** 精确构造器形参类型表（可选；多个同参数个数构造器时必须提供）。 */
        public final List<String> paramTypes;
        /** 构造参数 JSON 值数组（可为空数组 = 显式无参构造）。 */
        public final List<Object> args;

        public ConstructorPlan(List<String> paramTypes, List<Object> args) {
            this.paramTypes = paramTypes;
            this.args = args;
        }

        public boolean isEmpty() {
            return paramTypes == null && args == null;
        }
    }

    /**
     * 构造器本身抛出的异常（业务失败，不是链路错误）。
     * InvocationEngine 捕获后按 failed 状态 + 真实异常结构化回传。
     */
    public static final class ConstructorInvocationException extends Exception {
        private final Throwable target;

        public ConstructorInvocationException(Throwable target) {
            super(target);
            this.target = target;
        }

        public Throwable target() {
            return target;
        }
    }

    /** 解析结果：实例 + 描述（instance 非 null 时描述其实际类）。 */
    public static final class Resolved {
        public final Object instance;
        public final String kind;
        public final String actualType;
        /** 实例来自 Bean 容器时的 Bean 名（审计 / 展示）。 */
        public final String beanName;
        /** 实例是否代理（JDK proxy / CGLIB）。 */
        public final boolean proxied;

        Resolved(Object instance, String kind, String beanName) {
            this.instance = instance;
            this.kind = kind;
            this.beanName = beanName;
            this.actualType = instance == null ? null : instance.getClass().getName();
            this.proxied = instance != null && isProxy(instance.getClass());
        }
    }

    private final io.miyo.agent.spring.ContextDiscovery discovery;
    private final boolean allowNewInstanceWithoutConsent;

    public InstanceResolver(io.miyo.agent.spring.ContextDiscovery discovery,
                            boolean allowNewInstanceWithoutConsent) {
        this.discovery = discovery;
        this.allowNewInstanceWithoutConsent = allowNewInstanceWithoutConsent;
    }

    /**
     * 解析实例。consent = 用户已在 UI 确认「新建实例」副作用。
     * static → null instance；失败抛 IpcException（含诚实原因）。
     */
    public Resolved resolve(String kind, Class<?> targetClass, String beanName, boolean consent)
            throws Exception {
        return resolve(kind, targetClass, beanName, consent, null, null);
    }

    /**
     * 带构造参数计划的解析重载。
     *
     * @param plan    构造参数（可空 = 无参构造）
     * @param session 参数适配器会话（用于构造参数中的框架类型 / 接口 Mock 转换）
     */
    public Resolved resolve(String kind, Class<?> targetClass, String beanName, boolean consent,
                            ConstructorPlan plan, AdapterSession session) throws Exception {
        if (KIND_STATIC.equals(kind)) {
            return new Resolved(null, KIND_STATIC, null);
        }
        if (KIND_BEAN.equals(kind)) {
            // 自动降级：先当 Bean 取，取不到再建临时实例。
            //
            // 前端实例策略 `auto` 对非静态方法一律发 `bean`，而目标类未必是 Bean
            // （工具类 / 未注册实现 / 静态持有型服务）。严格要求「必须先切到 new」
            // 会让最常见的调用直接报 `[not_found] Bean 不存在或无法解析`
            // （真实用户调用 `isDebtFullyCleared` 踩到）。这里按「Bean 优先」降级，
            // 既保住 Spring 场景拿到真实单例，又让普通类开箱可用。
            //
            // 安全边界不变：只有**无参构造**才降级；构造器副作用与 `new` 一致，
            // 但既然拿不到 Bean 就只剩这条路，且失败信息会明确说明走了降级。
            Resolved fromBean = resolveBeanOrNull(targetClass, beanName);
            if (fromBean != null) {
                return fromBean;
            }
            // 降级同样要过 consent 闸：构造器会执行，副作用与显式 new 等价。
            // 不在这里放宽，否则 `bean` 就成了一条绕过用户确认的副作用通道。
            if (!consent && !allowNewInstanceWithoutConsent) {
                throw new IpcException(Protocol.ERR_NOT_FOUND,
                        "未找到该类的 Spring Bean（" + targetClass.getName() + "）。"
                                + "降级为新建临时实例需要执行构造器（可能有副作用），"
                                + "请在参数区把「实例」切为「新建临时实例」并确认后重试；"
                                + "静态方法请切为「静态调用」。");
            }
            Resolved created;
            try {
                created = newInstance(targetClass, plan, session);
            } catch (ConstructorInvocationException e) {
                throw e; // 构造器自身抛异常：交给引擎按业务失败回传
            } catch (IpcException e) {
                // 无可用构造：把「不是 Bean」这个根因说清楚，而不是只报构造器缺失
                throw new IpcException(Protocol.ERR_NOT_FOUND,
                        "未找到该类的 Spring Bean，且无法新建实例（" + e.getMessage() + "）。"
                                + "若是静态方法请切为「静态调用」。");
            }
            return new Resolved(created.instance, KIND_NEW,
                    beanName == null ? null : beanName);
        }
        if (KIND_NEW.equals(kind)) {
            if (!consent && !allowNewInstanceWithoutConsent) {
                throw new IpcException(Protocol.ERR_CONSENT_REQUIRED,
                        "新建临时实例会执行目标类构造器（可能有副作用），需要用户确认（consent=true）");
            }
            return newInstance(targetClass, plan, session);
        }
        throw new IpcException(Protocol.ERR_BAD_ARGUMENTS,
                "未知实例解析方式：" + kind + "（static / bean / new）");
    }

    /**
     * 取 Bean，取不到返回 null（供 `bean` 策略降级）。
     *
     * 上下文本身不可用（未捕获 / 无 Spring）时不降级——那属于环境问题，
     * 建临时实例也未必有意义，交给调用方按原错误上报。
     */
    private Resolved resolveBeanOrNull(Class<?> targetClass, String beanName) throws Exception {
        io.miyo.agent.spring.ContextDiscovery.ContextHandle handle = discovery.activeContext();
        if (handle == null) {
            throw new IpcException(Protocol.ERR_UNSUPPORTED, discovery.unavailableReason());
        }
        Object bean = handle.getBean(beanName, targetClass);
        return bean == null ? null : new Resolved(bean, KIND_BEAN, beanName);
    }

    /**
     * 新建临时实例。
     *
     * - 未指定构造参数（plan 为空）：沿用无参构造；
     * - 指定 constructor_param_types：按形参类型精确匹配构造器；
     * - 只指定 constructor_args：按参数个数匹配（多个同个数构造器时要求精确类型表）；
     * - 构造参数经 ArgsConverter 转换（支持泛型与参数适配器）。
     */
    private Resolved newInstance(Class<?> targetClass, ConstructorPlan plan,
                                 AdapterSession session) throws Exception {
        if (plan == null || plan.isEmpty()) {
            Constructor<?> ctor;
            try {
                ctor = targetClass.getDeclaredConstructor();
            } catch (NoSuchMethodException e) {
                throw new IpcException(Protocol.ERR_UNSUPPORTED,
                        "类没有无参构造，无法新建临时实例：" + targetClass.getName()
                                + "。可用构造器：" + describeConstructors(targetClass)
                                + "；请在参数区填写构造参数（constructor_args）后重试。"
                                + "若该类是 Spring Bean，请改用 Bean 调用。");
            }
            return instantiate(ctor, new Object[0]);
        }
        List<Object> rawArgs = plan.args == null ? new ArrayList<Object>() : plan.args;
        Constructor<?> ctor = selectConstructor(targetClass, plan.paramTypes, rawArgs.size());
        Object[] javaArgs = convertConstructorArgs(ctor, rawArgs, session);
        return instantiate(ctor, javaArgs);
    }

    /** 按参数表 / 参数个数选择构造器；失败给出可用构造器清单。 */
    private static Constructor<?> selectConstructor(Class<?> targetClass, List<String> paramTypes,
                                                    int argCount) {
        Constructor<?>[] ctors = targetClass.getDeclaredConstructors();
        if (paramTypes != null) {
            for (Constructor<?> ctor : ctors) {
                if (ctor.isSynthetic()) {
                    continue;
                }
                Class<?>[] types = ctor.getParameterTypes();
                if (types.length != paramTypes.size()) {
                    continue;
                }
                boolean match = true;
                for (int i = 0; i < types.length; i++) {
                    if (!types[i].getName().equals(paramTypes.get(i))) {
                        match = false;
                        break;
                    }
                }
                if (match) {
                    return ctor;
                }
            }
            throw new IpcException(Protocol.ERR_BAD_ARGUMENTS,
                    "找不到匹配的构造器：" + targetClass.getName() + "(" + paramTypes + ")。可用构造器："
                            + describeConstructors(targetClass));
        }
        List<Constructor<?>> candidates = new ArrayList<Constructor<?>>();
        for (Constructor<?> ctor : ctors) {
            if (!ctor.isSynthetic() && ctor.getParameterCount() == argCount) {
                candidates.add(ctor);
            }
        }
        if (candidates.isEmpty()) {
            throw new IpcException(Protocol.ERR_BAD_ARGUMENTS,
                    "构造参数个数不匹配：没有接收 " + argCount + " 个参数的构造器（"
                            + targetClass.getName() + "）。可用构造器："
                            + describeConstructors(targetClass));
        }
        if (candidates.size() > 1) {
            throw new IpcException(Protocol.ERR_BAD_ARGUMENTS,
                    "存在 " + candidates.size() + " 个接收 " + argCount + " 个参数的构造器，"
                            + "必须提供 constructor_param_types 精确匹配：" + targetClass.getName()
                            + " 可用构造器：" + describeConstructors(targetClass));
        }
        return candidates.get(0);
    }

    private static Object[] convertConstructorArgs(Constructor<?> ctor, List<Object> rawArgs,
                                                   AdapterSession session) {
        Class<?>[] types = ctor.getParameterTypes();
        if (rawArgs.size() != types.length) {
            throw new IpcException(Protocol.ERR_BAD_ARGUMENTS,
                    "构造参数个数不匹配：构造器需要 " + types.length + " 个参数，收到 " + rawArgs.size());
        }
        java.lang.reflect.Type[] generics = ctor.getGenericParameterTypes();
        ArgsConverter converter = new ArgsConverter(session);
        Object[] out = new Object[types.length];
        for (int i = 0; i < types.length; i++) {
            try {
                out[i] = converter.convert(rawArgs.get(i), types[i],
                        generics.length == types.length ? generics[i] : null);
            } catch (IllegalArgumentException e) {
                throw new IpcException(Protocol.ERR_BAD_ARGUMENTS,
                        "第 " + (i + 1) + " 个构造参数转换失败：" + e.getMessage());
            }
        }
        return out;
    }

    /** 反射实例化（构造器抛异常 → 结构化业务失败）。 */
    private static Resolved instantiate(Constructor<?> ctor, Object[] javaArgs) throws Exception {
        try {
            ctor.setAccessible(true);
            Object instance = ctor.newInstance(javaArgs);
            return new Resolved(instance, KIND_NEW, null);
        } catch (InvocationTargetException e) {
            Throwable cause = e.getCause() != null ? e.getCause() : e;
            throw new ConstructorInvocationException(cause);
        }
    }

    /** 构造器清单（methods.list 返回给前端，用于构造参数编辑与失败提示）。 */
    public static List<Map<String, Object>> constructorsInfo(Class<?> cls) {
        List<Map<String, Object>> out = new ArrayList<Map<String, Object>>();
        if (cls == null) {
            return out;
        }
        for (Constructor<?> ctor : cls.getDeclaredConstructors()) {
            if (ctor.isSynthetic()) {
                continue;
            }
            Map<String, Object> item = new LinkedHashMap<String, Object>();
            List<String> paramTypes = new ArrayList<String>();
            List<Map<String, Object>> params = new ArrayList<Map<String, Object>>();
            Class<?>[] types = ctor.getParameterTypes();
            java.lang.reflect.Type[] generics = ctor.getGenericParameterTypes();
            Parameter[] declared = ctor.getParameters();
            for (int i = 0; i < types.length; i++) {
                paramTypes.add(types[i].getName());
                Map<String, Object> p = new LinkedHashMap<String, Object>();
                boolean named = declared.length == types.length && declared[i].isNamePresent();
                p.put("name", named ? declared[i].getName() : "arg" + i);
                p.put("type", types[i].getName());
                p.put("generic", generics.length == types.length
                        ? generics[i].getTypeName() : types[i].getName());
                p.put("inferred_name", !named);
                params.add(p);
            }
            item.put("param_types", paramTypes);
            item.put("params", params);
            item.put("public", Modifier.isPublic(ctor.getModifiers()));
            out.add(item);
        }
        return out;
    }

    /** 可读构造器摘要：`Foo(int, String) / Foo()`。 */
    public static String describeConstructors(Class<?> cls) {
        if (cls == null) {
            return "（未知）";
        }
        List<String> parts = new ArrayList<String>();
        for (Constructor<?> ctor : cls.getDeclaredConstructors()) {
            if (ctor.isSynthetic()) {
                continue;
            }
            StringBuilder sb = new StringBuilder();
            sb.append(cls.getSimpleName()).append('(');
            Class<?>[] types = ctor.getParameterTypes();
            for (int i = 0; i < types.length; i++) {
                if (i > 0) {
                    sb.append(", ");
                }
                sb.append(types[i].getSimpleName());
            }
            sb.append(')');
            parts.add(sb.toString());
        }
        return parts.isEmpty() ? "（无可用构造器）" : String.join(" / ", parts);
    }

    /** 代理判定（JDK proxy / CGLIB 类名模式 / cglib 子类包名）。 */
    public static boolean isProxy(Class<?> cls) {
        if (java.lang.reflect.Proxy.isProxyClass(cls)) {
            return true;
        }
        String name = cls.getName();
        return name.contains("$$") || name.startsWith("com.sun.proxy.");
    }

    /** 代理描述（Bean 列表展示）。 */
    public static Map<String, Object> proxyInfo(Class<?> cls) {
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("proxy", isProxy(cls));
        if (java.lang.reflect.Proxy.isProxyClass(cls)) {
            out.put("proxy_kind", "jdk_dynamic");
            List<String> ifaces = new ArrayList<String>();
            for (Class<?> iface : cls.getInterfaces()) {
                ifaces.add(iface.getName());
            }
            out.put("proxy_interfaces", ifaces);
        } else if (isProxy(cls)) {
            out.put("proxy_kind", "cglib");
            out.put("proxy_super", cls.getSuperclass() != null ? cls.getSuperclass().getName() : null);
        }
        return out;
    }

    /** 是否可以直接实例化（有可用的无参构造；包私有也算——setAccessible 可开）。 */
    public static boolean canInstantiate(Class<?> cls) {
        if (cls == null || cls.isInterface() || Modifier.isAbstract(cls.getModifiers())
                || cls.isEnum()) {
            return false;
        }
        try {
            cls.getDeclaredConstructor();
            return true;
        } catch (NoSuchMethodException e) {
            return false;
        }
    }
}
