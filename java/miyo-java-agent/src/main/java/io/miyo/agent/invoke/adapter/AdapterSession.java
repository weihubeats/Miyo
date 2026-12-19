package io.miyo.agent.invoke.adapter;

import java.lang.reflect.Type;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;

import io.miyo.agent.spring.ContextDiscovery;

/**
 * 适配器会话：一次 invoke 调用对应一个会话，持有适配器实例与执行后报告。
 *
 * 注册顺序即匹配优先级：专用适配器（Kafka / Servlet / Spring 上下文）在前，
 * 通用接口 Mock 兜底在后。
 */
public final class AdapterSession {

    private final ContextDiscovery discovery;
    private final List<ParamAdapter> adapters = new ArrayList<ParamAdapter>();

    public AdapterSession(ContextDiscovery discovery) {
        this.discovery = discovery;
        adapters.add(new KafkaConsumerRecordAdapter());
        adapters.add(new KafkaProducerRecordAdapter());
        adapters.add(new KafkaAcknowledgmentAdapter());
        adapters.add(new ServletRequestAdapter());
        adapters.add(new ServletResponseAdapter());
        adapters.add(new ServletSessionAdapter());
        adapters.add(new SpringApplicationContextAdapter());
        adapters.add(new SpringMessageAdapter());
        adapters.add(new InterfaceMockAdapter());
    }

    public ContextDiscovery discovery() {
        return discovery;
    }

    /** 找到首个支持该目标类型的适配器；无则返回 null。 */
    public ParamAdapter find(Class<?> target, String typeName) {
        for (ParamAdapter adapter : adapters) {
            try {
                if (adapter.supports(target, typeName)) {
                    return adapter;
                }
            } catch (Throwable ignored) {
                // 单个适配器探测异常不影响其它适配器
            }
        }
        return null;
    }

    /** 所有支持该目标类型的适配器 id（按注册优先级排序；用于类型元信息展示）。 */
    public List<String> matchingAdapterIds(Class<?> target, String typeName) {
        List<String> out = new ArrayList<String>();
        for (ParamAdapter adapter : adapters) {
            try {
                if (adapter.supports(target, typeName)) {
                    out.add(adapter.id());
                }
            } catch (Throwable ignored) {
                // 单个适配器探测异常不影响其它适配器
            }
        }
        return out;
    }

    /** 某个适配器 id 对应的实例（测试 / 断言用）。 */
    public ParamAdapter adapterById(String id) {
        for (ParamAdapter adapter : adapters) {
            if (adapter.id().equals(id)) {
                return adapter;
            }
        }
        return null;
    }

    /** 收集所有已参与适配器的报告（无报告的跳过）。 */
    public List<Map<String, Object>> collectReports() {
        List<Map<String, Object>> out = new ArrayList<Map<String, Object>>();
        for (ParamAdapter adapter : adapters) {
            try {
                Map<String, Object> report = adapter.report();
                if (report != null) {
                    out.add(report);
                }
            } catch (Throwable ignored) {
                // 报告收集失败不影响调用结果
            }
        }
        return out;
    }

    /** 清理全部适配器（调用结束 / 异常统一执行）。 */
    public void cleanup() {
        for (ParamAdapter adapter : adapters) {
            try {
                adapter.cleanup();
            } catch (Throwable ignored) {
                // 清理失败不影响调用结果
            }
        }
    }

    /** 供适配器构造使用的上下文（每次调用现建，避免跨调用共享状态）。 */
    public AdapterContext context(final ValueConverterCallback converter) {
        return new AdapterContext(new AdapterContext.ValueConverter() {
            @Override
            public Object convert(Object value, Class<?> target, Type genericHint) {
                return converter.convert(value, target, genericHint);
            }
        }, discovery);
    }

    /** 内部转换回调（避免 adapter 包直接依赖 ArgsConverter）。 */
    public interface ValueConverterCallback {
        Object convert(Object value, Class<?> target, Type genericHint);
    }
}
