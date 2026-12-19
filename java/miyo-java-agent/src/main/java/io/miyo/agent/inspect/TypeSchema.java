package io.miyo.agent.inspect;

import java.lang.reflect.Field;
import java.lang.reflect.Modifier;
import java.lang.reflect.Type;
import java.util.ArrayList;
import java.util.Collection;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;

import io.miyo.agent.invoke.InstanceResolver;
import io.miyo.agent.invoke.adapter.AdapterSession;
import io.miyo.agent.spring.ContextDiscovery;

/**
 * 类型结构描述（参数编辑器的「对象构造模式」与复杂参数分类依据）。
 *
 * 纯反射生成，不猜业务语义：
 * - kind：scalar / date / enum / array / collection / map / pojo / interface / abstract / framework；
 * - fields：POJO 字段（含继承链，忽略 static / synthetic / 编译器合成字段），供可视化构造器渲染；
 * - enum_constants：枚举常量名；
 * - constructors：构造器形参元信息（复用 {@link InstanceResolver#constructorsInfo}）；
 * - adapter_ids：支持该类型的参数适配器 id（Kafka / Servlet / Spring / 接口 Mock）；
 * - reason：无法通过 JSON 自动构造时的可操作说明（不伪造可构造性）。
 */
public final class TypeSchema {

    private static final int MAX_FIELDS = 120;
    private static final int MAX_FIELD_DEPTH = 4;

    /** 常见第三方 / 框架包前缀（用于区分业务 POJO 与框架对象）。 */
    private static final String[] FRAMEWORK_PREFIXES = {
            "org.springframework.", "org.apache.", "javax.servlet.", "jakarta.",
            "org.hibernate.", "org.apache.ibatis.", "org.mybatis.", "com.fasterxml.",
            "com.alibaba.", "io.netty.", "org.redisson.", "io.lettuce.", "redis.clients.",
            "org.eclipse.", "org.jboss.", "io.undertow.", "org.glassfish.", "reactor.",
            "io.projectreactor.", "com.google.protobuf.", "org.elasticsearch.", "co.elastic.",
            "software.amazon.", "com.amazonaws.", "org.slf4j.", "ch.qos.logback.",
    };

    /** 依赖运行时上下文的类型名特征（框架对象里需要容器/连接才能工作的类型）。 */
    private static final String[] RUNTIME_CONTEXT_HINTS = {
            "Context", "Request", "Response", "Session", "Connection", "Client",
            "Template", "Manager", "Repository", "EntityManager", "SqlSession",
            "Acknowledgment", "ConsumerRecord", "ProducerRecord", "BeanFactory",
            "Environment", "Servlet", "Controller", "Handler",
    };

    private TypeSchema() {}

    /** 描述一个类（cls 为 null 时返回 unknown 占位，不抛异常）。 */
    public static Map<String, Object> describe(Class<?> cls, ContextDiscovery discovery) {
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        if (cls == null) {
            out.put("name", "");
            out.put("simple_name", "");
            out.put("package_name", "");
            out.put("kind", "unknown");
            out.put("third_party", false);
            out.put("runtime_context", false);
            out.put("constructible", false);
            out.put("has_no_arg_ctor", false);
            out.put("fields", new ArrayList<Map<String, Object>>());
            out.put("enum_constants", new ArrayList<String>());
            out.put("constructors", new ArrayList<Map<String, Object>>());
            out.put("adapter_ids", new ArrayList<String>());
            out.put("reason", "类型未加载，无法获取结构信息");
            return out;
        }
        String name = cls.getName();
        int dot = name.lastIndexOf('.');
        out.put("name", name);
        out.put("simple_name", cls.getSimpleName());
        out.put("package_name", dot > 0 ? name.substring(0, dot) : "");

        List<String> adapterIds = new ArrayList<String>();
        try {
            adapterIds = new AdapterSession(discovery).matchingAdapterIds(cls, name);
        } catch (Throwable ignored) {
            // 适配器探测失败不影响类型描述
        }
        boolean thirdParty = isThirdParty(name);
        boolean hasNoArg = hasNoArgConstructor(cls);

        String kind;
        if (isScalar(cls)) {
            kind = "scalar";
        } else if (isDateLike(cls)) {
            kind = "date";
        } else if (cls.isEnum()) {
            kind = "enum";
        } else if (cls.isArray()) {
            kind = "array";
        } else if (Collection.class.isAssignableFrom(cls)) {
            kind = "collection";
        } else if (Map.class.isAssignableFrom(cls)) {
            kind = "map";
        } else if (cls.isInterface()) {
            kind = "interface";
        } else if (Modifier.isAbstract(cls.getModifiers())) {
            kind = "abstract";
        } else if (thirdParty) {
            kind = "framework";
        } else {
            kind = "pojo";
        }
        out.put("kind", kind);
        out.put("third_party", thirdParty);
        boolean runtimeContext = thirdParty && (cls.isInterface() || matchesRuntimeHint(cls.getSimpleName())
                || adapterIds.contains("spring_application_context")
                || adapterIds.contains("servlet_request")
                || adapterIds.contains("servlet_response")
                || adapterIds.contains("servlet_session")
                || adapterIds.contains("kafka_acknowledgment"));
        out.put("runtime_context", runtimeContext);
        out.put("has_no_arg_ctor", hasNoArg);
        boolean constructible = "pojo".equals(kind) && hasNoArg;
        out.put("constructible", constructible);

        List<Map<String, Object>> fields = new ArrayList<Map<String, Object>>();
        if ("pojo".equals(kind)) {
            collectFields(cls, fields, 0);
        }
        out.put("fields", fields);

        List<String> constants = new ArrayList<String>();
        if (cls.isEnum()) {
            try {
                Object[] values = cls.getEnumConstants();
                if (values != null) {
                    for (Object v : values) {
                        constants.add(((Enum<?>) v).name());
                    }
                }
            } catch (Throwable ignored) {
                // 枚举常量读取失败：保持空列表
            }
        }
        out.put("enum_constants", constants);
        out.put("constructors", InstanceResolver.constructorsInfo(cls));
        out.put("adapter_ids", adapterIds);
        out.put("reason", reasonOf(cls, kind, thirdParty, hasNoArg, adapterIds));
        return out;
    }

    private static String reasonOf(Class<?> cls, String kind, boolean thirdParty,
                                   boolean hasNoArg, List<String> adapterIds) {
        if ("interface".equals(kind)) {
            if (hasSpecificAdapter(adapterIds)) {
                return "接口类型，可由参数适配器构造：" + specificAdapters(adapterIds);
            }
            return "接口类型无法通过 JSON 自动构造；可使用接口 Mock（{\"__mock\": true, \"returns\": {...}}）"
                    + "或为该接口配置参数适配器";
        }
        if ("abstract".equals(kind)) {
            return "抽象类无法通过 JSON 自动构造；需要参数适配器或改用具体实现类型";
        }
        if ("framework".equals(kind)) {
            if (hasSpecificAdapter(adapterIds)) {
                return "第三方框架对象，可由参数适配器构造：" + specificAdapters(adapterIds);
            }
            return "第三方框架对象（" + cls.getName() + "），通常依赖运行时上下文，无法通过 JSON 自动构造；"
                    + "请使用参数适配器，或避免直接调用需要该类型参数的方法";
        }
        if ("pojo".equals(kind) && !hasNoArg) {
            return "缺少无参构造函数，且无法按构造器参数名注入；"
                    + "请为该类型配置参数适配器，或使用带 -parameters 编译的构造器参数名";
        }
        return "";
    }

    private static boolean hasSpecificAdapter(List<String> ids) {
        for (String id : ids) {
            if (!"interface_mock".equals(id)) {
                return true;
            }
        }
        return false;
    }

    private static String specificAdapters(List<String> ids) {
        StringBuilder sb = new StringBuilder();
        for (String id : ids) {
            if ("interface_mock".equals(id)) {
                continue;
            }
            if (sb.length() > 0) {
                sb.append(", ");
            }
            sb.append(id);
        }
        return sb.toString();
    }

    private static boolean isScalar(Class<?> cls) {
        if (cls.isPrimitive()) {
            return true;
        }
        return cls == String.class || cls == CharSequence.class
                || cls == Boolean.class || cls == Character.class
                || cls == Byte.class || cls == Short.class || cls == Integer.class
                || cls == Long.class || cls == Float.class || cls == Double.class
                || cls == java.math.BigDecimal.class || cls == java.math.BigInteger.class
                || cls == Number.class;
    }

    private static boolean isDateLike(Class<?> cls) {
        if (cls == java.util.Date.class || cls == java.sql.Date.class
                || cls == java.sql.Time.class || cls == java.sql.Timestamp.class) {
            return true;
        }
        String name = cls.getName();
        return name.startsWith("java.time.") && !name.startsWith("java.time.zone.");
    }

    private static boolean isThirdParty(String name) {
        for (String prefix : FRAMEWORK_PREFIXES) {
            if (name.startsWith(prefix)) {
                return true;
            }
        }
        return false;
    }

    private static boolean matchesRuntimeHint(String simpleName) {
        for (String hint : RUNTIME_CONTEXT_HINTS) {
            if (simpleName.contains(hint)) {
                return true;
            }
        }
        return false;
    }

    private static boolean hasNoArgConstructor(Class<?> cls) {
        try {
            cls.getDeclaredConstructor();
            return true;
        } catch (Throwable ignored) {
            return false;
        }
    }

    private static void collectFields(Class<?> cls, List<Map<String, Object>> out, int depth) {
        if (cls == null || cls == Object.class || depth > MAX_FIELD_DEPTH || out.size() >= MAX_FIELDS) {
            return;
        }
        Field[] declared;
        try {
            declared = cls.getDeclaredFields();
        } catch (Throwable ignored) {
            return;
        }
        for (Field field : declared) {
            if (out.size() >= MAX_FIELDS) {
                return;
            }
            int mods = field.getModifiers();
            if (Modifier.isStatic(mods) || field.isSynthetic() || field.getName().startsWith("$")) {
                continue;
            }
            Map<String, Object> item = new LinkedHashMap<String, Object>();
            item.put("name", field.getName());
            item.put("type", field.getType().getName());
            Type generic = field.getGenericType();
            item.put("generic", generic instanceof Class ? "" : generic.getTypeName());
            item.put("primitive", field.getType().isPrimitive());
            List<String> annotations = new ArrayList<String>();
            try {
                for (java.lang.annotation.Annotation a : field.getDeclaredAnnotations()) {
                    annotations.add(a.annotationType().getName());
                }
            } catch (Throwable ignored) {
                // 注解不可读：保持空列表
            }
            item.put("annotations", annotations);
            out.add(item);
        }
        collectFields(cls.getSuperclass(), out, depth + 1);
    }
}
