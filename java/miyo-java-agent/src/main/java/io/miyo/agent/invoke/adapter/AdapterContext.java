package io.miyo.agent.invoke.adapter;

import java.lang.reflect.Type;

import io.miyo.agent.spring.ContextDiscovery;

/**
 * 适配器构造上下文：提供递归值转换（key/value/嵌套字段）与 Spring 上下文访问。
 */
public final class AdapterContext {

    /** 值转换回调（由 ArgsConverter 提供，支持嵌套泛型递归转换）。 */
    public interface ValueConverter {
        Object convert(Object value, Class<?> target, Type genericHint);
    }

    private final ValueConverter converter;
    private final ContextDiscovery discovery;

    public AdapterContext(ValueConverter converter, ContextDiscovery discovery) {
        this.converter = converter;
        this.discovery = discovery;
    }

    public Object convert(Object value, Class<?> target, Type genericHint) {
        return converter.convert(value, target, genericHint);
    }

    public ContextDiscovery discovery() {
        return discovery;
    }
}
