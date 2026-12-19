package io.miyo.agent.inspect;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertNotNull;
import static org.junit.Assert.assertTrue;

import java.util.List;
import java.util.Map;

import org.junit.Test;

import com.example.params.ParamFixtures;

/** 类型结构描述（对象构造模式 / 复杂参数分类依据）单测。 */
public class TypeSchemaTest {

    @SuppressWarnings("unchecked")
    private static List<Map<String, Object>> listOf(Map<String, Object> schema, String key) {
        return (List<Map<String, Object>>) schema.get(key);
    }

    @Test
    public void pojoSchemaExposesFieldsAndConstructibility() {
        Map<String, Object> schema = TypeSchema.describe(ParamFixtures.Order.class, null);
        assertEquals("pojo", schema.get("kind"));
        assertEquals(Boolean.TRUE, schema.get("constructible"));
        assertEquals(Boolean.TRUE, schema.get("has_no_arg_ctor"));
        assertEquals(Boolean.FALSE, schema.get("third_party"));
        List<Map<String, Object>> fields = listOf(schema, "fields");
        assertTrue(fields.size() >= 8);
        Map<String, Object> address = fields.stream()
                .filter(f -> "address".equals(f.get("name"))).findFirst().orElse(null);
        assertNotNull(address);
        assertEquals("com.example.params.ParamFixtures$Address", address.get("type"));
        Map<String, Object> addresses = fields.stream()
                .filter(f -> "addresses".equals(f.get("name"))).findFirst().orElse(null);
        assertNotNull(addresses);
        assertTrue(String.valueOf(addresses.get("generic")).contains("Address"));
    }

    @Test
    public void enumSchemaExposesConstants() {
        Map<String, Object> schema = TypeSchema.describe(ParamFixtures.Status.class, null);
        assertEquals("enum", schema.get("kind"));
        assertEquals(3, ((List<?>) schema.get("enum_constants")).size());
        assertTrue(((List<?>) schema.get("enum_constants")).contains("PAID"));
    }

    @Test
    public void noDefaultCtorReportsReasonAndConstructors() {
        Map<String, Object> schema = TypeSchema.describe(ParamFixtures.NoDefaultCtor.class, null);
        assertEquals("pojo", schema.get("kind"));
        assertEquals(Boolean.FALSE, schema.get("constructible"));
        assertEquals(Boolean.FALSE, schema.get("has_no_arg_ctor"));
        assertTrue(String.valueOf(schema.get("reason")).contains("无参构造"));
        assertFalse(((List<?>) schema.get("constructors")).isEmpty());
    }

    @Test
    public void interfaceAbstractAndScalarKinds() {
        Map<String, Object> iface = TypeSchema.describe(ParamFixtures.Greeter.class, null);
        assertEquals("interface", iface.get("kind"));
        assertTrue(((List<?>) iface.get("adapter_ids")).contains("interface_mock"));
        assertTrue(String.valueOf(iface.get("reason")).contains("__mock"));

        Map<String, Object> abs = TypeSchema.describe(ParamFixtures.AbstractHandler.class, null);
        assertEquals("abstract", abs.get("kind"));
        assertTrue(String.valueOf(abs.get("reason")).contains("抽象类"));

        Map<String, Object> str = TypeSchema.describe(String.class, null);
        assertEquals("scalar", str.get("kind"));
        Map<String, Object> date = TypeSchema.describe(java.time.LocalDate.class, null);
        assertEquals("date", date.get("kind"));
        Map<String, Object> list = TypeSchema.describe(java.util.List.class, null);
        assertEquals("collection", list.get("kind"));
        Map<String, Object> map = TypeSchema.describe(java.util.Map.class, null);
        assertEquals("map", map.get("kind"));
        Map<String, Object> arr = TypeSchema.describe(String[].class, null);
        assertEquals("array", arr.get("kind"));
    }

    @Test
    public void frameworkTypeReportsAdapterAndRuntimeContext() {
        Map<String, Object> schema = TypeSchema.describe(
                org.apache.kafka.clients.consumer.ConsumerRecord.class, null);
        assertEquals("framework", schema.get("kind"));
        assertEquals(Boolean.TRUE, schema.get("third_party"));
        assertEquals(Boolean.TRUE, schema.get("runtime_context"));
        assertEquals(Boolean.FALSE, schema.get("constructible"));
        List<?> adapters = (List<?>) schema.get("adapter_ids");
        assertTrue(adapters.contains("kafka_consumer_record"));
        assertTrue(String.valueOf(schema.get("reason")).contains("kafka_consumer_record"));
    }

    @Test
    public void nullClassReturnsUnknownPlaceholder() {
        Map<String, Object> schema = TypeSchema.describe(null, null);
        assertEquals("unknown", schema.get("kind"));
        assertEquals(Boolean.FALSE, schema.get("constructible"));
    }
}
