package com.example.params;

import java.util.List;
import java.util.Map;

/** 参数转换 / 类型结构测试夹具（非 agent 包，避免命中黑名单）。 */
public final class ParamFixtures {

    private ParamFixtures() {}

    public enum Status {
        NEW, PAID, CANCELLED
    }

    public static class Address {
        private String city;
        private int zip;

        public Address() {}

        public Address(String city, int zip) {
            this.city = city;
            this.zip = zip;
        }

        public String getCity() {
            return city;
        }

        public void setCity(String city) {
            this.city = city;
        }

        public int getZip() {
            return zip;
        }

        public void setZip(int zip) {
            this.zip = zip;
        }
    }

    public static class Order {
        private String id;
        private long amount;
        private boolean urgent;
        private Status status;
        private Address address;
        private List<Address> addresses;
        private Map<String, Integer> counts;
        private String[] tags;

        public String getId() {
            return id;
        }

        public void setId(String id) {
            this.id = id;
        }

        public long getAmount() {
            return amount;
        }

        public void setAmount(long amount) {
            this.amount = amount;
        }

        public boolean isUrgent() {
            return urgent;
        }

        public void setUrgent(boolean urgent) {
            this.urgent = urgent;
        }

        public Status getStatus() {
            return status;
        }

        public void setStatus(Status status) {
            this.status = status;
        }

        public Address getAddress() {
            return address;
        }

        public void setAddress(Address address) {
            this.address = address;
        }

        public List<Address> getAddresses() {
            return addresses;
        }

        public void setAddresses(List<Address> addresses) {
            this.addresses = addresses;
        }

        public Map<String, Integer> getCounts() {
            return counts;
        }

        public void setCounts(Map<String, Integer> counts) {
            this.counts = counts;
        }

        public String[] getTags() {
            return tags;
        }

        public void setTags(String[] tags) {
            this.tags = tags;
        }
    }

    /** 无无参构造（且测试编译不带 -parameters，构造器参数名不可用）。 */
    public static class NoDefaultCtor {
        private final String name;
        private final int age;

        public NoDefaultCtor(String name, int age) {
            this.name = name;
            this.age = age;
        }

        public String getName() {
            return name;
        }

        public int getAge() {
            return age;
        }
    }

    public static abstract class AbstractHandler {
        public abstract String handle();
    }

    public interface Greeter {
        String greet(String name);
    }

    public static class Nested {
        private Order order;
        private List<Order> orders;
        private Map<String, List<Address>> addressBook;

        public Order getOrder() {
            return order;
        }

        public void setOrder(Order order) {
            this.order = order;
        }

        public List<Order> getOrders() {
            return orders;
        }

        public void setOrders(List<Order> orders) {
            this.orders = orders;
        }

        public Map<String, List<Address>> getAddressBook() {
            return addressBook;
        }

        public void setAddressBook(Map<String, List<Address>> addressBook) {
            this.addressBook = addressBook;
        }
    }
}
