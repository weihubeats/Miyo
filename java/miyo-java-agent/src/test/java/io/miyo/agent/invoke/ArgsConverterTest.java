package io.miyo.agent.invoke;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import java.lang.reflect.Method;
import java.math.BigDecimal;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.time.LocalDate;
import java.time.LocalDateTime;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Optional;

import org.junit.Test;

import com.example.params.ParamFixtures;

import io.miyo.agent.invoke.adapter.AdapterSession;

/** 参数转换（任务四底层）：类型识别 / 嵌套泛型 / 日期 / 枚举 / 无默认构造 / 可选类型。 */
public class ArgsConverterTest {

    private static Map<String, Object> map(Object... kv) {
        Map<String, Object> out = new LinkedHashMap<String, Object>();
        for (int i = 0; i + 1 < kv.length; i += 2) {
            out.put(String.valueOf(kv[i]), kv[i + 1]);
        }
        return out;
    }

    private static List<Object> list(Object... items) {
        return new ArrayList<Object>(Arrays.asList(items));
    }

    @Test
    public void scalarTypesConvertedFromJson() {
        ArgsConverter c = new ArgsConverter();
        assertEquals("hi", c.convert("hi", String.class));
        assertEquals(42, c.convert(42, Integer.class));
        assertEquals(42L, c.convert(42, long.class));
        assertEquals(true, c.convert(true, Boolean.class));
        assertEquals(1.5f, c.convert(1.5, Float.class));
        assertEquals(2.25d, c.convert("2.25", Double.class));
        assertEquals(new BigDecimal("12.30"), c.convert("12.30", BigDecimal.class));
        assertEquals('x', c.convert("x", char.class));
    }

    @Test
    public void enumConversionAndErrorListsConstants() {
        ArgsConverter c = new ArgsConverter();
        assertEquals(ParamFixtures.Status.PAID, c.convert("PAID", ParamFixtures.Status.class));
        try {
            c.convert("UNKNOWN", ParamFixtures.Status.class);
            fail("expected enum error");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("不存在常量：UNKNOWN"));
            assertTrue(e.getMessage().contains("NEW"));
            assertTrue(e.getMessage().contains("PAID"));
        }
    }

    @Test
    public void dateTypesAcceptMillisAndIsoString() {
        ArgsConverter c = new ArgsConverter();
        java.util.Date fromMillis = (java.util.Date) c.convert(1700000000000L, java.util.Date.class);
        assertEquals(1700000000000L, fromMillis.getTime());
        java.util.Date fromIso = (java.util.Date) c.convert("2026-01-02T03:04:05", java.util.Date.class);
        assertNotNull(fromIso);
        java.sql.Timestamp ts = (java.sql.Timestamp) c.convert("2026-01-02 03:04:05", java.sql.Timestamp.class);
        assertEquals(2026, ts.toLocalDateTime().getYear());
        assertEquals(LocalDate.of(2026, 1, 2), c.convert("2026-01-02", LocalDate.class));
        assertEquals(LocalDateTime.of(2026, 1, 2, 3, 4, 5),
                c.convert("2026-01-02 03:04:05", LocalDateTime.class));
        assertEquals(Instant.parse("2026-01-02T03:04:05Z"),
                c.convert("2026-01-02T03:04:05Z", Instant.class));
        assertEquals(Instant.parse("2026-01-02T03:04:05Z"),
                c.convert("2026-01-02T11:04:05+08:00", Instant.class));
        try {
            c.convert("not-a-date", java.util.Date.class);
            fail("expected date parse error");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("无法解析日期时间"));
        }
    }

    @Test
    public void nestedPojoListMapAndArrayConversion() {
        ArgsConverter c = new ArgsConverter();
        Map<String, Object> json = map(
                "id", "o-1",
                "amount", 99,
                "urgent", true,
                "status", "PAID",
                "address", map("city", "Shanghai", "zip", 200000),
                "addresses", list(map("city", "Beijing", "zip", 100000), map("city", "Shenzhen", "zip", 518000)),
                "counts", map("a", 1, "b", "2"),
                "tags", list("x", "y"));
        ParamFixtures.Order order = (ParamFixtures.Order) c.convert(json, ParamFixtures.Order.class, null);
        assertEquals("o-1", order.getId());
        assertEquals(99L, order.getAmount());
        assertTrue(order.isUrgent());
        assertEquals(ParamFixtures.Status.PAID, order.getStatus());
        assertEquals("Shanghai", order.getAddress().getCity());
        assertEquals(2, order.getAddresses().size());
        assertEquals("Shenzhen", order.getAddresses().get(1).getCity());
        assertEquals(Integer.valueOf(2), order.getCounts().get("b"));
        assertEquals(Arrays.asList("x", "y"), Arrays.asList(order.getTags()));
        assertTrue(c.warnings().isEmpty());
    }

    @Test
    public void deeplyNestedGenericsConvertRecursively() {
        ArgsConverter c = new ArgsConverter();
        Map<String, Object> json = map(
                "order", map("id", "n-1", "amount", 1),
                "orders", list(map("id", "n-2", "amount", 2)),
                "addressBook", map("home", list(map("city", "Hangzhou", "zip", 310000))));
        ParamFixtures.Nested nested =
                (ParamFixtures.Nested) c.convert(json, ParamFixtures.Nested.class, null);
        assertEquals("n-1", nested.getOrder().getId());
        assertEquals("n-2", nested.getOrders().get(0).getId());
        ParamFixtures.Address addr = nested.getAddressBook().get("home").get(0);
        assertEquals("Hangzhou", addr.getCity());
    }

    @Test
    public void collectionImplMatchesInterfaceAndGenericElementType() throws Exception {
        ArgsConverter c = new ArgsConverter();
        Method m = Holder.class.getDeclaredMethod("sets", java.util.Set.class);
        Object converted = c.convert(list("a", "b", "a"), java.util.Set.class, m.getGenericParameterTypes()[0]);
        assertTrue(converted instanceof LinkedHashSet);
        assertEquals(2, ((java.util.Set<?>) converted).size());

        Method listOfList = Holder.class.getDeclaredMethod("listOfList", List.class);
        Object nested = c.convert(list(list("x")), List.class, listOfList.getGenericParameterTypes()[0]);
        assertEquals(Arrays.asList("x"), ((List<?>) nested).get(0));
    }

    @Test
    public void mapKeysAndValuesConvertedByGenericType() throws Exception {
        ArgsConverter c = new ArgsConverter();
        Method m = Holder.class.getDeclaredMethod("enumMap", Map.class);
        @SuppressWarnings("unchecked")
        Map<ParamFixtures.Status, Integer> converted = (Map<ParamFixtures.Status, Integer>) c.convert(
                map("PAID", "5"), Map.class, m.getGenericParameterTypes()[0]);
        assertEquals(Integer.valueOf(5), converted.get(ParamFixtures.Status.PAID));
    }

    @Test
    public void optionalWrapsInnerValue() throws Exception {
        ArgsConverter c = new ArgsConverter();
        Method m = Holder.class.getDeclaredMethod("opt", Optional.class);
        @SuppressWarnings("unchecked")
        Optional<ParamFixtures.Address> converted = (Optional<ParamFixtures.Address>) c.convert(
                map("city", "Suzhou", "zip", 215000), Optional.class, m.getGenericParameterTypes()[0]);
        assertTrue(converted.isPresent());
        assertEquals("Suzhou", converted.get().getCity());
        assertEquals(Optional.empty(), c.convert(null, Optional.class, m.getGenericParameterTypes()[0]));
    }

    @Test
    public void noDefaultConstructorReportsActionableError() {
        ArgsConverter c = new ArgsConverter();
        try {
            c.convert(map("name", "a", "age", 1), ParamFixtures.NoDefaultCtor.class, null);
            fail("expected no-default-ctor error");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("需要无参构造"));
            assertTrue(e.getMessage().contains("参数适配器"));
            assertTrue(e.getMessage().contains("NoDefaultCtor"));
        }
    }

    @Test
    public void constructorInjectionWorksWhenParameterNamesPresent() throws Exception {
        javax.tools.JavaCompiler compiler = javax.tools.ToolProvider.getSystemJavaCompiler();
        if (compiler == null) {
            return; // 无编译器环境（JRE）：跳过
        }
        Path dir = Files.createTempDirectory("miyo-param-fixture");
        Path srcDir = dir.resolve("src");
        Path outDir = dir.resolve("out");
        Files.createDirectories(srcDir);
        Files.createDirectories(outDir);
        Path source = srcDir.resolve("CtorDto.java");
        String code = "public class CtorDto {\n"
                + "  private final String name;\n"
                + "  private final int count;\n"
                + "  public CtorDto(String name, int count) { this.name = name; this.count = count; }\n"
                + "  public String name() { return name; }\n"
                + "  public int count() { return count; }\n"
                + "}\n";
        Files.write(source, code.getBytes(StandardCharsets.UTF_8));
        int rc = compiler.run(null, null, null,
                "-parameters", "-d", outDir.toString(), source.toString());
        assertEquals(0, rc);
        try (java.net.URLClassLoader loader = new java.net.URLClassLoader(
                new java.net.URL[] {outDir.toUri().toURL()}, getClass().getClassLoader())) {
            Class<?> cls = loader.loadClass("CtorDto");
            Object bean = new ArgsConverter().convert(map("name", "bob", "count", 3), cls, null);
            assertEquals("bob", cls.getMethod("name").invoke(bean));
            assertEquals(3, cls.getMethod("count").invoke(bean));
        }
    }

    @Test
    public void interfaceWithoutAdapterReportsMockHint() {
        ArgsConverter plain = new ArgsConverter();
        try {
            plain.convert(map("x", 1), ParamFixtures.Greeter.class, null);
            fail("expected interface error");
        } catch (IllegalArgumentException e) {
            assertTrue(e.getMessage().contains("接口类型"));
            assertTrue(e.getMessage().contains("__mock"));
            assertTrue(e.getMessage().contains("未启用参数适配器"));
        }
        ArgsConverter withSession = new ArgsConverter(new AdapterSession(null));
        Object proxy = withSession.convert(map("__mock", true, "returns", map("greet", "hi")),
                ParamFixtures.Greeter.class, null);
        try {
            assertEquals("hi", ParamFixtures.Greeter.class.getMethod("greet", String.class)
                    .invoke(proxy, "x"));
        } catch (Exception e) {
            fail(e.toString());
        }
    }

    @Test
    public void unknownDtoKeyProducesWarning() {
        ArgsConverter c = new ArgsConverter();
        c.convert(map("id", "1", "noSuchField", 1), ParamFixtures.Order.class, null);
        assertEquals(1, c.warnings().size());
        assertTrue(c.warnings().get(0).contains("noSuchField"));
    }

    @SuppressWarnings("unused")
    private static final class Holder {
        void sets(java.util.Set<String> values) {}

        void listOfList(List<List<String>> values) {}

        void enumMap(Map<ParamFixtures.Status, Integer> values) {}

        void opt(Optional<ParamFixtures.Address> value) {}
    }
}
