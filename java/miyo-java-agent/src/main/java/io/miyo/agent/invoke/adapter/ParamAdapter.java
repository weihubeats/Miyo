package io.miyo.agent.invoke.adapter;

import java.util.Map;

/**
 * 参数适配器统一接口（任务五）。
 *
 * 生命周期（由 {@link AdapterSession} 统一调度）：
 * 1. {@link #supports}：参数类型识别（按目标 Class / 类型名判定是否归本适配器处理）；
 * 2. {@link #build}：参数构造（把 JSON 值 / Mock 配置变成目标 Java 类型实例）；
 * 3. 参数验证在 {@link #build} 内完成（非法配置抛 IllegalArgumentException，带可读原因）；
 * 4. 执行前准备 / 执行后收集：{@link #report()} 返回本次适配器状态（如 Acknowledgment
 *    是否被调用、ServletResponse 写入的状态码/响应体、Mock 方法调用记录）；
 * 5. {@link #cleanup()}：资源清理（在调用结束后无论成功失败都会执行）。
 *
 * 扩展方式：新增适配器只需实现本接口并注册进 {@link AdapterSession} 的适配器列表，
 * 不要把新框架逻辑塞进 ArgsConverter。
 */
public interface ParamAdapter {

    /** 适配器稳定标识（写入 invoke 响应的 adapter_reports，供 UI / 审计展示）。 */
    String id();

    /** 参数类型识别：是否由本适配器构造。 */
    boolean supports(Class<?> target, String typeName);

    /**
     * 参数构造。value 为 JSON 原生形态（Map / List / 标量 / null），
     * 无法构造时抛 IllegalArgumentException（中文可读原因）。
     */
    Object build(AdapterContext context, Object value, Class<?> target,
                 java.lang.reflect.Type genericHint) throws Exception;

    /** 执行后收集适配器状态；未参与本次调用返回 null。 */
    default Map<String, Object> report() {
        return null;
    }

    /** 资源清理（调用结束 / 异常统一执行）。 */
    default void cleanup() {
    }
}
