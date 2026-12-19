package io.miyo.agent.invoke;

import java.lang.reflect.Array;
import java.lang.reflect.Constructor;
import java.lang.reflect.Field;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.lang.reflect.ParameterizedType;
import java.lang.reflect.Type;
import java.lang.reflect.WildcardType;
import java.lang.reflect.GenericArrayType;
import java.math.BigDecimal;
import java.math.BigInteger;
import java.util.ArrayList;
import java.util.Collection;
import java.util.Deque;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.LinkedList;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Queue;
import java.util.Set;
import java.util.SortedSet;
import java.util.TreeSet;

import io.miyo.agent.invoke.adapter.AdapterContext;
import io.miyo.agent.invoke.adapter.AdapterSession;
import io.miyo.agent.invoke.adapter.ParamAdapter;

/**
 * 参数转换：JSON（Map/List/标量）→ 方法形参类型的 Java 对象。
 *
 * 支持：基本类型与包装类型、String/char、枚举、BigDecimal/BigInteger、
 * 日期时间（java.util.Date / java.sql.* / java.time.*，接受毫秒时间戳或 ISO-8601 字符串）、
 * Optional、集合（List/Set/Queue，元素按泛型递归，支持嵌套泛型）、Map（键值按泛型递归）、
 * 数组（含泛型数组）、自定义 DTO（无参构造 + 字段 / setter 注入；无无参构造时尝试按
 * 构造器参数名注入），深度受限。泛型擦除导致元素类型不可判时，元素保留 JSON 原生形态。
 *
 * 复杂参数类型（接口 / 抽象类 / 无默认构造 / 框架对象）不猜测构造方式：
 * 先交给参数适配器，未命中则抛出带可操作建议的明确错误。
 */
public final class ArgsConverter {

    /** DTO 注入深度上限（防深嵌套递归）。 */
    private static final int MAX_DEPTH = 12;

    private final List<String> warnings = new ArrayList<>();
    /** 参数适配器会话（可空：无适配器时退回基础转换）。 */
    private final AdapterSession session;
    private final AdapterContext adapterContext;

    public ArgsConverter() {
        this(null);
    }

    public ArgsConverter(AdapterSession session) {
        this.session = session;
        this.adapterContext = session == null ? null
                : session.context(new AdapterSession.ValueConverterCallback() {
                    @Override
                    public Object convert(Object value, Class<?> target,
                                          Type genericHint) {
                        return ArgsConverter.this.convert(value, target, genericHint);
                    }
                });
    }

    public List<String> warnings() {
        return warnings;
    }

    public AdapterSession session() {
        return session;
    }

    /** 按目标类型转换单个参数；失败抛 IllegalArgumentException（bad_arguments）。 */
    public Object convert(Object value, Class<?> target) {
        return convert(value, target, null);
    }

    /**
     * 泛型感知转换：genericHint 提供目标位置的泛型信息（字段 / setter 形参的
     * {@code getGenericType()}），List&lt;Item&gt; / Map&lt;String,Item&gt; 等嵌套元素
     * 得以递归到具体类型；无提示时元素保留 JSON 原生形态（擦除限制）。
     */
    public Object convert(Object value, Class<?> target, Type genericHint) {
        if (value == null) {
            if (target == Optional.class) {
                return Optional.empty();
            }
            if (target.isPrimitive()) {
                throw new IllegalArgumentException("基本类型参数不能为 null：" + target.getName());
            }
            return null;
        }
        if (target == Object.class) {
            return value;
        }
        if (target == String.class) {
            return String.valueOf(jsonScalar(value));
        }
        if (target == Character.class || target == char.class) {
            String s = String.valueOf(jsonScalar(value));
            if (s.length() != 1) {
                throw new IllegalArgumentException("char 参数必须是单字符字符串，收到：" + s);
            }
            return s.charAt(0);
        }
        if (target == Boolean.class || target == boolean.class) {
            if (value instanceof Boolean) {
                return value;
            }
            throw new IllegalArgumentException("期望 boolean，收到 " + kindOf(value));
        }
        if (target == Byte.class || target == byte.class) {
            return checkedNumber(value, "byte").byteValueExact();
        }
        if (target == Short.class || target == short.class) {
            return checkedNumber(value, "short").shortValueExact();
        }
        if (target == Integer.class || target == int.class) {
            return checkedNumber(value, "int").intValueExact();
        }
        if (target == Long.class || target == long.class) {
            return checkedNumber(value, "long").longValueExact();
        }
        if (target == Float.class || target == float.class) {
            return checkedNumber(value, "float").floatValue();
        }
        if (target == Double.class || target == double.class) {
            return checkedNumber(value, "double").doubleValue();
        }
        if (target == BigDecimal.class) {
            return new BigDecimal(checkedNumber(value, "decimal").toString());
        }
        if (target == BigInteger.class) {
            return checkedNumber(value, "BigInteger").toBigIntegerExact();
        }
        if (isDateLike(target)) {
            return convertTemporal(value, target);
        }
        if (target.isEnum()) {
            String name = String.valueOf(jsonScalar(value));
            try {
                @SuppressWarnings({"unchecked", "rawtypes"})
                Object enumValue = Enum.valueOf((Class<? extends Enum>) target, name);
                return enumValue;
            } catch (IllegalArgumentException e) {
                throw new IllegalArgumentException("枚举 " + target.getName()
                        + " 不存在常量：" + name + "（可选：" + enumConstants(target) + "）");
            }
        }
        if (target == Optional.class) {
            Type inner = typeArg(genericHint, 0);
            if (value == null) {
                return Optional.empty();
            }
            if (inner == null) {
                return Optional.of(value);
            }
            Class<?> raw = rawClass(inner);
            if (raw == Object.class) {
                return Optional.of(value);
            }
            return Optional.ofNullable(convert(value, raw, inner));
        }
        if (target.isArray()) {
            return convertArray(value, target.getComponentType(), genericHint);
        }
        if (Collection.class.isAssignableFrom(target)) {
            return convertCollection(value, target, genericHint);
        }
        if (Map.class.isAssignableFrom(target)) {
            return convertMap(value, target, genericHint);
        }
        // 参数适配器：框架类型（Kafka / Servlet / Spring 上下文 / 自定义接口 Mock）
        // 先于 DTO 注入与抽象类型报错处理，由独立适配器构造。
        if (session != null) {
            ParamAdapter adapter = session.find(target, target.getName());
            if (adapter != null) {
                try {
                    return adapter.build(adapterContext, value, target, genericHint);
                } catch (IllegalArgumentException e) {
                    throw e;
                } catch (Exception e) {
                    Throwable cause = e instanceof InvocationTargetException
                            && e.getCause() != null ? e.getCause() : e;
                    throw new IllegalArgumentException("参数适配器 " + adapter.id()
                            + " 构造 " + target.getName() + " 失败："
                            + (cause.getMessage() != null ? cause.getMessage()
                            : cause.getClass().getName()), cause);
                }
            }
        }
        if (target.isInterface() || Modifier.isAbstract(target.getModifiers())) {
            String kind = target.isInterface() ? "接口类型 " : "抽象类 ";
            throw new IllegalArgumentException(kind + target.getName()
                    + " 无法自动构造：需要参数适配器或 Mock 配置"
                    + "（例如 {\"__mock\": true, \"returns\": {...}}）"
                    + (session == null ? "；当前调用未启用参数适配器" : "；当前没有适配器支持该类型"));
        }
        if (value instanceof Map) {
            return populateBean((Map<?, ?>) value, target, 0);
        }
        throw new IllegalArgumentException("无法把 " + kindOf(value) + " 转换为 " + target.getName());
    }

    private static Object jsonScalar(Object value) {
        return value;
    }

    // ---------- 日期时间 ----------

    private static boolean isDateLike(Class<?> cls) {
        if (cls == java.util.Date.class || cls == java.sql.Date.class
                || cls == java.sql.Time.class || cls == java.sql.Timestamp.class) {
            return true;
        }
        String name = cls.getName();
        return name.startsWith("java.time.") && !name.startsWith("java.time.zone.");
    }

    private Object convertTemporal(Object value, Class<?> target) {
        String name = target.getName();
        if ("java.util.Date".equals(name) || "java.sql.Timestamp".equals(name)
                || "java.sql.Date".equals(name) || "java.sql.Time".equals(name)) {
            long millis = epochMillis(value);
            if ("java.sql.Timestamp".equals(name)) {
                return new java.sql.Timestamp(millis);
            }
            if ("java.sql.Date".equals(name)) {
                return new java.sql.Date(millis);
            }
            if ("java.sql.Time".equals(name)) {
                return new java.sql.Time(millis);
            }
            return new java.util.Date(millis);
        }
        if (value instanceof Number) {
            long millis = ((Number) value).longValue();
            java.time.Instant instant = java.time.Instant.ofEpochMilli(millis);
            java.time.ZoneId zone = java.time.ZoneId.systemDefault();
            switch (name) {
                case "java.time.Instant":
                    return instant;
                case "java.time.LocalDate":
                    return java.time.LocalDateTime.ofInstant(instant, zone).toLocalDate();
                case "java.time.LocalDateTime":
                    return java.time.LocalDateTime.ofInstant(instant, zone);
                case "java.time.LocalTime":
                    return java.time.LocalDateTime.ofInstant(instant, zone).toLocalTime();
                case "java.time.ZonedDateTime":
                    return java.time.ZonedDateTime.ofInstant(instant, zone);
                case "java.time.OffsetDateTime":
                    return java.time.OffsetDateTime.ofInstant(instant, zone);
                case "java.time.OffsetTime":
                    return java.time.OffsetDateTime.ofInstant(instant, zone).toOffsetTime();
                case "java.time.Year":
                    return java.time.Year.of(java.time.LocalDateTime.ofInstant(instant, zone).getYear());
                case "java.time.YearMonth":
                    return java.time.YearMonth.from(java.time.LocalDateTime.ofInstant(instant, zone));
                default:
                    throw new IllegalArgumentException("不支持的日期时间类型：" + name);
            }
        }
        String text = String.valueOf(jsonScalar(value)).trim();
        try {
            switch (name) {
                case "java.time.Instant":
                    try {
                        return java.time.Instant.parse(text);
                    } catch (java.time.format.DateTimeParseException e) {
                        return java.time.OffsetDateTime.parse(text).toInstant();
                    }
                case "java.time.LocalDate":
                    return java.time.LocalDate.parse(text);
                case "java.time.LocalDateTime":
                    return java.time.LocalDateTime.parse(normalizeDateTime(text));
                case "java.time.LocalTime":
                    return java.time.LocalTime.parse(text);
                case "java.time.ZonedDateTime":
                    return java.time.ZonedDateTime.parse(text);
                case "java.time.OffsetDateTime":
                    return java.time.OffsetDateTime.parse(text);
                case "java.time.OffsetTime":
                    return java.time.OffsetTime.parse(text);
                case "java.time.Duration":
                    return java.time.Duration.parse(text);
                case "java.time.Period":
                    return java.time.Period.parse(text);
                case "java.time.Year":
                    return java.time.Year.parse(text);
                case "java.time.YearMonth":
                    return java.time.YearMonth.parse(text);
                case "java.time.MonthDay":
                    return java.time.MonthDay.parse(text);
                default:
                    throw new IllegalArgumentException("不支持的日期时间类型：" + name);
            }
        } catch (java.time.format.DateTimeParseException e) {
            throw new IllegalArgumentException("无法解析 " + target.getSimpleName() + "：" + text
                    + "（支持 ISO-8601，如 2026-01-02T03:04:05 或 2026-01-02）");
        }
    }

    private static String normalizeDateTime(String text) {
        String normalized = text.trim().replace(' ', 'T');
        if (normalized.length() == 10) {
            return normalized + "T00:00:00";
        }
        return normalized;
    }

    private long epochMillis(Object value) {
        if (value instanceof Number) {
            return ((Number) value).longValue();
        }
        String text = String.valueOf(jsonScalar(value)).trim();
        if (text.matches("-?\\d+")) {
            try {
                return Long.parseLong(text);
            } catch (NumberFormatException ignored) {
                // 超长数字：回落日期字符串解析
            }
        }
        try {
            return java.time.Instant.parse(text).toEpochMilli();
        } catch (Exception ignored) {
            // 尝试下一种格式
        }
        try {
            return java.time.OffsetDateTime.parse(text).toInstant().toEpochMilli();
        } catch (Exception ignored) {
            // 尝试下一种格式
        }
        try {
            return java.time.LocalDateTime.parse(normalizeDateTime(text))
                    .atZone(java.time.ZoneId.systemDefault()).toInstant().toEpochMilli();
        } catch (Exception ignored) {
            // 尝试下一种格式
        }
        try {
            return java.time.LocalDate.parse(text)
                    .atStartOfDay(java.time.ZoneId.systemDefault()).toInstant().toEpochMilli();
        } catch (Exception ignored) {
            // 全部失败：统一报错
        }
        throw new IllegalArgumentException("无法解析日期时间：" + text
                + "（支持毫秒时间戳或 ISO-8601 字符串，如 2026-01-02T03:04:05）");
    }

    private static String enumConstants(Class<?> target) {
        try {
            Object[] values = target.getEnumConstants();
            if (values == null || values.length == 0) {
                return "";
            }
            StringBuilder sb = new StringBuilder();
            for (Object v : values) {
                if (sb.length() > 0) {
                    sb.append(", ");
                }
                sb.append(((Enum<?>) v).name());
            }
            return sb.toString();
        } catch (Throwable ignored) {
            return "";
        }
    }

    private BigDecimal checkedNumber(Object value, String targetName) {
        if (value instanceof Number) {
            if (value instanceof Double || value instanceof Float) {
                return new BigDecimal(value.toString());
            }
            if (value instanceof Long || value instanceof Integer || value instanceof Short
                    || value instanceof Byte) {
                return BigDecimal.valueOf(((Number) value).longValue());
            }
            return new BigDecimal(value.toString());
        }
        if (value instanceof String) {
            try {
                return new BigDecimal(((String) value).trim());
            } catch (NumberFormatException e) {
                throw new IllegalArgumentException("字符串不是合法数字：" + value);
            }
        }
        throw new IllegalArgumentException("期望数字（" + targetName + "），收到 " + kindOf(value));
    }

    // ---------- 泛型工具 ----------

    private static Type typeArg(Type generic, int index) {
        if (!(generic instanceof ParameterizedType)) {
            return null;
        }
        Type[] args = ((ParameterizedType) generic).getActualTypeArguments();
        if (index < 0 || index >= args.length) {
            return null;
        }
        Type t = args[index];
        if (t instanceof WildcardType) {
            Type[] upper = ((WildcardType) t).getUpperBounds();
            return upper.length > 0 ? upper[0] : Object.class;
        }
        return t;
    }

    private static Class<?> rawClass(Type type) {
        if (type == null) {
            return Object.class;
        }
        if (type instanceof Class) {
            return (Class<?>) type;
        }
        if (type instanceof ParameterizedType) {
            return rawClass(((ParameterizedType) type).getRawType());
        }
        if (type instanceof WildcardType) {
            Type[] upper = ((WildcardType) type).getUpperBounds();
            return upper.length > 0 ? rawClass(upper[0]) : Object.class;
        }
        if (type instanceof GenericArrayType) {
            Class<?> component = rawClass(((GenericArrayType) type).getGenericComponentType());
            return Array.newInstance(component, 0).getClass();
        }
        return Object.class;
    }

    // ---------- 数组 / 集合 / Map ----------

    private Object convertArray(Object value, Class<?> component, Type genericHint) {
        if (!(value instanceof List)) {
            throw new IllegalArgumentException("数组参数必须是 JSON 数组，收到 " + kindOf(value));
        }
        Type elementHint = null;
        if (genericHint instanceof GenericArrayType) {
            elementHint = ((GenericArrayType) genericHint).getGenericComponentType();
        } else if (genericHint instanceof ParameterizedType) {
            // 某些反射实现把泛型数组描述为 ParameterizedType：忽略，退回擦除组件类型
            elementHint = null;
        }
        List<?> items = (List<?>) value;
        Object array = Array.newInstance(component, items.size());
        for (int i = 0; i < items.size(); i++) {
            Object converted = elementHint == null
                    ? convert(items.get(i), component)
                    : convert(items.get(i), component, elementHint);
            Array.set(array, i, converted);
        }
        return array;
    }

    private Object convertCollection(Object value, Class<?> target,
                                     Type genericHint) {
        if (!(value instanceof List)) {
            throw new IllegalArgumentException("集合参数必须是 JSON 数组，收到 " + kindOf(value));
        }
        Type elementHint = typeArg(genericHint, 0);
        Class<?> elementType = rawClass(elementHint);
        Collection<Object> collection;
        if (target.isInterface() || Modifier.isAbstract(target.getModifiers())) {
            if (SortedSet.class.isAssignableFrom(target)) {
                collection = new TreeSet<>();
            } else if (Set.class.isAssignableFrom(target)) {
                collection = new LinkedHashSet<>();
            } else if (Queue.class.isAssignableFrom(target) || Deque.class.isAssignableFrom(target)) {
                collection = new LinkedList<>();
            } else {
                collection = new ArrayList<>();
            }
        } else {
            try {
                @SuppressWarnings("unchecked")
                Collection<Object> built =
                        (Collection<Object>) target.getDeclaredConstructor().newInstance();
                collection = built;
            } catch (ReflectiveOperationException e) {
                throw new IllegalArgumentException(
                        "集合类型无法实例化（需要 no-arg 构造）：" + target.getName());
            }
        }
        for (Object item : (List<?>) value) {
            collection.add(elementHint == null || elementType == Object.class ? item
                    : convert(item, elementType, elementHint));
        }
        return collection;
    }

    private Object convertMap(Object value, Class<?> target,
                              Type genericHint) {
        if (!(value instanceof Map)) {
            throw new IllegalArgumentException("Map 参数必须是 JSON 对象，收到 " + kindOf(value));
        }
        Type keyHint = typeArg(genericHint, 0);
        Type valueHint = typeArg(genericHint, 1);
        Class<?> keyType = rawClass(keyHint);
        Class<?> valueType = rawClass(valueHint);
        Map<?, ?> source = (Map<?, ?>) value;
        Map<Object, Object> out = new LinkedHashMap<>();
        for (Map.Entry<?, ?> entry : source.entrySet()) {
            Object key = entry.getKey();
            if (keyHint != null && keyType != Object.class && keyType != String.class) {
                key = convert(key, keyType, keyHint);
            }
            Object converted = valueHint == null || valueType == Object.class
                    ? entry.getValue()
                    : convert(entry.getValue(), valueType, valueHint);
            out.put(key, converted);
        }
        if (target.isInterface() || Modifier.isAbstract(target.getModifiers())) {
            return out;
        }
        try {
            @SuppressWarnings("unchecked")
            Map<Object, Object> built =
                    (Map<Object, Object>) target.getDeclaredConstructor().newInstance();
            built.putAll(out);
            return built;
        } catch (ReflectiveOperationException e) {
            throw new IllegalArgumentException(
                    "Map 类型无法实例化（需要 no-arg 构造）：" + target.getName());
        }
    }

    // ---------- DTO ----------

    /** DTO 注入：public 字段优先，其次 setter，未知键记 warning。 */
    private Object populateBean(Map<?, ?> source, Class<?> target, int depth) {
        if (depth > MAX_DEPTH) {
            throw new IllegalArgumentException("DTO 嵌套超过深度上限 " + MAX_DEPTH);
        }
        Constructor<?> ctor = null;
        try {
            ctor = target.getDeclaredConstructor();
        } catch (NoSuchMethodException ignored) {
            // 无无参构造：尝试按带参数名的构造器注入
        } catch (Throwable ignored) {
            // 反射元数据受限：走统一报错
        }
        if (ctor == null) {
            return populateBeanViaConstructor(source, target);
        }
        Object bean;
        try {
            ctor.setAccessible(true);
            bean = ctor.newInstance();
        } catch (ReflectiveOperationException e) {
            Throwable cause = e instanceof InvocationTargetException && e.getCause() != null
                    ? e.getCause() : e;
            throw new IllegalArgumentException(
                    "DTO 构造失败（无参构造执行异常）：" + target.getName() + "：" + cause, cause);
        }
        Class<?> cursor = target;
        while (cursor != null && cursor != Object.class) {
            for (Field field : cursor.getDeclaredFields()) {
                if (Modifier.isStatic(field.getModifiers()) || field.isSynthetic()) {
                    continue;
                }
                Object raw = source.get(field.getName());
                if (raw == null && !source.containsKey(field.getName())) {
                    continue;
                }
                try {
                    field.setAccessible(true);
                    field.set(bean, convert(raw, field.getType(), field.getGenericType()));
                } catch (IllegalAccessException e) {
                    throw new IllegalArgumentException(
                            "字段注入失败：" + target.getName() + "." + field.getName());
                }
            }
            cursor = cursor.getSuperclass();
        }
        // setter 优先级高于同名字段注入（重跑一遍，语义对齐 JavaBean）。
        for (Method method : target.getMethods()) {
            String name = method.getName();
            if (!name.startsWith("set") || name.length() <= 3
                    || method.getParameterCount() != 1
                    || method.getDeclaringClass() == Object.class) {
                continue;
            }
            String property = Character.toLowerCase(name.charAt(3)) + name.substring(4);
            if (!source.containsKey(property)) {
                continue;
            }
            try {
                method.invoke(bean, convert(source.get(property),
                        method.getParameterTypes()[0], method.getGenericParameterTypes()[0]));
            } catch (InvocationTargetException e) {
                Throwable cause = e.getCause() != null ? e.getCause() : e;
                throw new IllegalArgumentException(
                        "setter 注入失败：" + target.getName() + "." + name + "：" + cause, cause);
            } catch (ReflectiveOperationException e) {
                throw new IllegalArgumentException(
                        "setter 注入失败：" + target.getName() + "." + name);
            }
        }
        for (Object keyObj : source.keySet()) {
            String key = String.valueOf(keyObj);
            if (!beanHasProperty(target, key)) {
                warnings.add("DTO " + target.getName() + " 无属性：" + key + "（已忽略）");
            }
        }
        return bean;
    }

    /**
     * 无无参构造时的兜底：按「带参数名（-parameters）且参数都能在 JSON 中找到」的
     * 构造器注入；找不到则给出带构造器清单与可用方式的明确错误（不伪造可构造性）。
     */
    private Object populateBeanViaConstructor(Map<?, ?> source, Class<?> target) {
        Constructor<?>[] candidates;
        try {
            candidates = target.getDeclaredConstructors();
        } catch (Throwable ignored) {
            candidates = new Constructor<?>[0];
        }
        Constructor<?> best = null;
        java.lang.reflect.Parameter[] bestParams = null;
        for (Constructor<?> candidate : candidates) {
            if (candidate.isSynthetic()) {
                continue;
            }
            java.lang.reflect.Parameter[] params;
            try {
                params = candidate.getParameters();
            } catch (Throwable ignored) {
                continue;
            }
            boolean allNamed = true;
            for (java.lang.reflect.Parameter p : params) {
                if (!p.isNamePresent()) {
                    allNamed = false;
                    break;
                }
            }
            if (!allNamed) {
                continue;
            }
            boolean allPresent = true;
            for (java.lang.reflect.Parameter p : params) {
                if (!source.containsKey(p.getName())) {
                    allPresent = false;
                    break;
                }
            }
            if (!allPresent) {
                continue;
            }
            if (best == null || params.length > bestParams.length) {
                best = candidate;
                bestParams = params;
            }
        }
        if (best == null) {
            throw new IllegalArgumentException(
                    "DTO 无法实例化（需要无参构造，或带参数名的构造器）：" + target.getName()
                            + "；可用构造器：" + InstanceResolver.describeConstructors(target)
                            + "；可用方式：为该类型配置参数适配器，或在参数 JSON 中提供与构造器参数名匹配的键"
                            + "（需编译带 -parameters）");
        }
        Class<?>[] types = best.getParameterTypes();
        Type[] generics = best.getGenericParameterTypes();
        Object[] args = new Object[bestParams.length];
        for (int i = 0; i < bestParams.length; i++) {
            String name = bestParams[i].getName();
            try {
                args[i] = convert(source.get(name), types[i],
                        generics.length == types.length ? generics[i] : null);
            } catch (IllegalArgumentException e) {
                throw new IllegalArgumentException("构造参数 " + target.getSimpleName() + "."
                        + name + " 转换失败：" + e.getMessage(), e);
            }
        }
        try {
            best.setAccessible(true);
            Object bean = best.newInstance(args);
            for (Object keyObj : source.keySet()) {
                String key = String.valueOf(keyObj);
                boolean used = false;
                for (java.lang.reflect.Parameter p : bestParams) {
                    if (p.getName().equals(key)) {
                        used = true;
                        break;
                    }
                }
                if (!used) {
                    warnings.add("DTO " + target.getName() + " 构造器未使用参数键：" + key + "（已忽略）");
                }
            }
            return bean;
        } catch (InvocationTargetException e) {
            Throwable cause = e.getCause() != null ? e.getCause() : e;
            throw new IllegalArgumentException("构造器执行失败：" + target.getSimpleName() + "："
                    + cause.getClass().getName()
                    + (cause.getMessage() != null ? ": " + cause.getMessage() : ""), cause);
        } catch (ReflectiveOperationException e) {
            throw new IllegalArgumentException("构造器调用失败：" + target.getName() + "：" + e.getMessage(), e);
        }
    }

    private static boolean beanHasProperty(Class<?> type, String property) {
        Class<?> cursor = type;
        while (cursor != null && cursor != Object.class) {
            for (Field field : cursor.getDeclaredFields()) {
                if (field.getName().equals(property)) {
                    return true;
                }
            }
            cursor = cursor.getSuperclass();
        }
        for (Method method : type.getMethods()) {
            String name = method.getName();
            if (name.length() > 3 && (name.startsWith("set") || name.startsWith("get"))
                    && Character.toLowerCase(name.charAt(3)) == Character.toLowerCase(property.charAt(0))
                    && name.regionMatches(true, 4, property, 1, property.length() - 1)) {
                return true;
            }
        }
        return false;
    }

    static String kindOf(Object value) {
        if (value == null) {
            return "null";
        }
        if (value instanceof Map) {
            return "object";
        }
        if (value instanceof List) {
            return "array";
        }
        if (value instanceof String) {
            return "string";
        }
        if (value instanceof Number) {
            return "number";
        }
        if (value instanceof Boolean) {
            return "boolean";
        }
        return value.getClass().getName();
    }
}
