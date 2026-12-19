package io.miyo.agent.invoke.adapter;

import java.lang.reflect.Type;
import java.util.LinkedHashMap;
import java.util.Map;

import io.miyo.agent.spring.ContextDiscovery;

/**
 * Spring ApplicationContext 适配器：注入目标 JVM 中**真实运行**的 Spring 容器。
 *
 * 不伪造上下文：没有捕获到活动上下文时明确报错（带 ContextDiscovery 的原因），
 * 绝不返回 Mock 对象。report 中 mock=false，并给出 context_id / 实际类型。
 */
public final class SpringApplicationContextAdapter implements ParamAdapter {

    public static final String ID = "spring_application_context";

    private boolean used;
    private String contextId;
    private String contextClass;

    @Override
    public String id() {
        return ID;
    }

    @Override
    public boolean supports(Class<?> target, String typeName) {
        String name = typeName != null ? typeName : (target != null ? target.getName() : "");
        return name.equals("org.springframework.context.ApplicationContext")
                || name.equals("org.springframework.context.ConfigurableApplicationContext")
                || name.equals("org.springframework.web.context.WebApplicationContext")
                || name.equals("org.springframework.beans.factory.BeanFactory")
                || name.equals("org.springframework.beans.factory.ListableBeanFactory");
    }

    @Override
    public Object build(AdapterContext context, Object value, Class<?> target, Type genericHint) {
        used = true;
        ContextDiscovery discovery = context == null ? null : context.discovery();
        if (discovery == null) {
            throw new IllegalArgumentException(
                    "Spring 上下文适配器不可用：Agent 未装配 Spring 上下文发现组件");
        }
        ContextDiscovery.ContextHandle handle = discovery.activeContext();
        if (handle == null) {
            String reason = discovery.unavailableReason();
            throw new IllegalArgumentException(
                    "未找到活动的 Spring 容器上下文（" + (reason == null || reason.isEmpty() ? "未捕获" : reason)
                            + "）；无法注入真实 ApplicationContext（不会用 Mock 伪造）");
        }
        Object springContext = handle.context();
        if (springContext == null || !target.isInstance(springContext)) {
            throw new IllegalArgumentException(
                    "当前捕获的 Spring 上下文类型 " + (springContext == null ? "null"
                            : springContext.getClass().getName())
                            + " 不是 " + target.getName() + "，无法注入");
        }
        contextId = handle.id();
        contextClass = springContext.getClass().getName();
        return springContext;
    }

    @Override
    public Map<String, Object> report() {
        if (!used) {
            return null;
        }
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        out.put("adapter", ID);
        out.put("mock", false);
        out.put("context_id", contextId);
        out.put("context_class", contextClass);
        out.put("note", "注入目标 JVM 中真实运行的 Spring 容器上下文");
        return out;
    }
}
