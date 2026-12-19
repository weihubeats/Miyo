package io.miyo.agent.invoke;

import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Set;

/**
 * 调用风险策略（Agent 侧硬闸 + 风险分级，供 UI 提示与二次确认）。
 *
 * 硬闸（blocked）：类名黑名单（前缀）+ 可赋值性闸（拿到 Class 对象后按
 * 类型判定——覆盖 ClassLoader / Runtime 的任意子类）。
 * 分级（destructive）：方法名命中破坏性动词（删除 / 支付 / 关闭…）——
 * 仅提示，Miyo UI 负责二次确认；Agent 不拦。
 */
public final class RiskPolicy {

    /** 类名前缀黑名单（与 Miyo 侧 SecurityPolicy 同源双保险）。 */
    private static final String[] BLACKLISTED_PREFIXES = {
            "java.lang.Runtime", "java.lang.ProcessBuilder", "java.lang.ProcessHandle",
            "java.lang.System", "java.lang.ClassLoader", "java.lang.SecurityManager",
            "java.lang.Thread", "java.lang.ThreadGroup", "java.lang.reflect.",
            "java.lang.invoke.", "java.lang.instrument.", "java.lang.Module",
            "java.lang.ModuleLayer", "javax.script.", "jdk.nashorn.", "jdk.dynalink.",
            "jdk.internal.", "sun.misc.Unsafe", "sun.reflect.", "io.miyo.agent.",
            "java.io.File", "java.io.RandomAccessFile", "java.nio.file.Files",
            "java.nio.file.Paths", "java.net.Socket", "java.net.ServerSocket",
            "javax.net.ssl.SSLSocketFactory",
    };

    /** 破坏性方法名动词（word 片段匹配，小写）。 */
    private static final Set<String> DESTRUCTIVE_WORDS = new HashSet<>(Arrays.asList(
            "delete", "remove", "drop", "truncate", "clear", "purge", "destroy",
            "shutdown", "exit", "halt", "kill", "stop", "restart", "reset",
            "exec", "pay", "charge", "refund", "transfer", "withdraw",
            "evict", "unsubscribe", "cancel", "revoke", "flush"));

    private static final Set<Class<?>> BLOCKED_TYPES = new HashSet<>(Arrays.asList(
            ClassLoader.class, java.lang.Runtime.class, java.lang.ProcessBuilder.class,
            java.lang.Thread.class, java.lang.ThreadGroup.class,
            java.lang.SecurityManager.class, java.lang.System.class));

    /** 硬闸：类名黑名单（发现期快筛）。 */
    public static boolean blacklisted(String className) {
        for (String prefix : BLACKLISTED_PREFIXES) {
            if (className.startsWith(prefix)) {
                return true;
            }
        }
        return false;
    }

    /**
     * 硬闸：可赋值性判定（调用期强校验）。黑名单前缀只按名字匹配，
     * 这里按类型兜底——任何 ClassLoader/Runtime/Thread 的子类一律拒绝。
     */
    public static String blockedTypeReason(Class<?> cls) {
        if (blacklisted(cls.getName())) {
            return "类命中黑名单：" + cls.getName();
        }
        for (Class<?> blocked : BLOCKED_TYPES) {
            if (blocked.isAssignableFrom(cls)) {
                return "类是受限类型（" + blocked.getName() + "）的实例/子类：禁止调用";
            }
        }
        // ProcessHandle 在 Java 9+，Java 8 编译目标用名字判断（前缀黑名单已含）
        return null;
    }

    /** 风险分级：blocked / destructive / construct（新建实例）/ safe。 */
    public static String riskLevel(Class<?> owner, Method method) {
        String blocked = blockedTypeReason(owner);
        if (blocked != null) {
            return "blocked";
        }
        if (isDestructiveName(method.getName())) {
            return "destructive";
        }
        if (!Modifier.isStatic(method.getModifiers())) {
            return "instance";
        }
        return "safe";
    }

    /** 风险原因（human 可读，UI tooltip）。 */
    public static String riskReason(Class<?> owner, Method method) {
        String blocked = blockedTypeReason(owner);
        if (blocked != null) {
            return blocked;
        }
        String name = method.getName().toLowerCase(Locale.ROOT);
        for (String word : DESTRUCTIVE_WORDS) {
            String w = word.endsWith("?") ? word.substring(0, word.length() - 1) : word;
            if (name.contains(w)) {
                return "方法名含破坏性动词（" + w + "）：执行前请确认副作用";
            }
        }
        if (!Modifier.isStatic(method.getModifiers())) {
            return "实例方法：需要 Bean 实例或新建临时实例（构造器可能带副作用）";
        }
        return null;
    }

    /** 破坏性动词判定（词边界：下划线 / 驼峰边界近似处理为 contains）。 */
    private static boolean isDestructiveName(String name) {
        String lower = name.toLowerCase(Locale.ROOT);
        for (String word : DESTRUCTIVE_WORDS) {
            if (lower.contains(word)) {
                return true;
            }
        }
        return false;
    }

    /**
     * 危险操作分类（任务五：执行前提醒 UI 展示具体风险，不靠方法名瞎猜）。
     *
     * 分类 id（稳定）：
     * - payment：支付 / 扣款 / 转账 / 提现
     * - refund：退款 / 冲正
     * - mq_ack：MQ 消息确认（acknowledge / commit offset）
     * - mq_publish：MQ 消息发送 / 发布
     * - db_write：数据库写入（insert / update / delete / save 等，结合持久层命名或注解）
     * - file：文件操作（上传 / 下载 / 导出 / 导入）
     * - http：外部 HTTP 调用 / HTTP 接口方法
     * - destructive：通用破坏性动词（删除 / 关闭 / 清理…）
     *
     * 仅用于提醒与二次确认，不拦截调用；无法判定的方法返回空列表。
     */
    public static List<String> riskCategories(Class<?> owner, Method method) {
        List<String> out = new ArrayList<>();
        if (method == null) {
            return out;
        }
        Set<String> tokens = tokens(method.getName());
        Set<String> annotationTokens = annotationTokens(method);
        if (hasAny(tokens, "pay", "payment", "charge", "transfer", "withdraw",
                "settle", "recharge", "payout", "deduct", "wallet", "deposit")) {
            out.add("payment");
        }
        if (hasAny(tokens, "refund", "reversal", "chargeback")) {
            out.add("refund");
        }
        if (hasAny(tokens, "acknowledge", "ack", "nack")
                || (hasAny(tokens, "commit") && hasAny(tokens, "offset"))) {
            out.add("mq_ack");
        }
        if (hasAny(tokens, "publish", "produce")
                || (hasAny(tokens, "send") && (hasAny(tokens, "message", "msg", "event", "mq")
                || hasAny(annotationTokens, "kafkatemplate", "rabbittemplate", "rocketmqtemplate")))) {
            out.add("mq_publish");
        }
        if (isDatabaseWrite(owner, tokens, annotationTokens)) {
            out.add("db_write");
        }
        if (hasAny(tokens, "upload", "download", "file", "files", "attachment", "export", "import")) {
            out.add("file");
        }
        if (hasAny(tokens, "http", "https", "fetch", "webhook", "url", "uri")
                || hasAny(annotationTokens, "getmapping", "postmapping", "putmapping",
                "deletemapping", "patchmapping", "requestmapping", "feignclient")
                || hasAny(tokens, "request") && hasAny(tokens, "remote", "external")) {
            out.add("http");
        }
        if (isDestructiveName(method.getName())) {
            out.add("destructive");
        }
        return out;
    }

    private static boolean isDatabaseWrite(Class<?> owner, Set<String> tokens,
                                           Set<String> annotationTokens) {
        boolean writeVerb = hasAny(tokens, "insert", "update", "delete", "remove", "save",
                "persist", "upsert", "truncate", "drop", "modify", "merge")
                || (hasAny(tokens, "write") && hasAny(tokens, "db", "database", "sql", "batch"));
        if (!writeVerb) {
            return false;
        }
        if (hasAny(annotationTokens, "transactional", "insert", "update", "delete",
                "modifying", "sqlupdate", "sqlinsert", "sqldelete")) {
            return true;
        }
        if (hasAny(tokens, "db", "database", "sql", "table", "row", "record", "entity")) {
            return true;
        }
        if (owner != null) {
            Set<String> ownerTokens = tokens(owner.getSimpleName());
            if (hasAny(ownerTokens, "repository", "mapper", "dao", "entity", "service",
                    "manager", "store", "storage", "persistence", "repo")) {
                return true;
            }
        }
        return false;
    }

    private static Set<String> annotationTokens(Method method) {
        Set<String> out = new HashSet<>();
        try {
            for (java.lang.annotation.Annotation annotation : method.getDeclaredAnnotations()) {
                out.add(annotation.annotationType().getSimpleName().toLowerCase(Locale.ROOT));
            }
        } catch (Throwable ignored) {
            // 注解元信息不可读：按无注解处理
        }
        return out;
    }

    /** 驼峰 / 下划线 / 连字符切词（小写）。 */
    static Set<String> tokens(String name) {
        Set<String> out = new HashSet<>();
        if (name == null) {
            return out;
        }
        StringBuilder cur = new StringBuilder();
        for (int i = 0; i < name.length(); i++) {
            char ch = name.charAt(i);
            if (!Character.isLetterOrDigit(ch)) {
                if (cur.length() > 0) {
                    out.add(cur.toString().toLowerCase(Locale.ROOT));
                    cur.setLength(0);
                }
                continue;
            }
            if (Character.isUpperCase(ch) && cur.length() > 0) {
                out.add(cur.toString().toLowerCase(Locale.ROOT));
                cur.setLength(0);
            }
            cur.append(ch);
        }
        if (cur.length() > 0) {
            out.add(cur.toString().toLowerCase(Locale.ROOT));
        }
        return out;
    }

    private static boolean hasAny(Set<String> tokens, String... words) {
        for (String word : words) {
            if (tokens.contains(word)) {
                return true;
            }
        }
        return false;
    }

    private RiskPolicy() {
    }
}
