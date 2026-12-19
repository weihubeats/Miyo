package com.example.wallet;

import org.apache.kafka.clients.consumer.ConsumerRecord;
import org.springframework.context.ApplicationContext;
import org.springframework.kafka.support.Acknowledgment;

/**
 * 测试用业务夹具（刻意放在非 io.miyo.agent 包：Agent 黑名单禁止调用自身包下类型）。
 */
public final class WalletFixtures {

    private WalletFixtures() {
    }

    public static class OrderEvent {
        public String orderId;
        public long amount;
    }

    public static class MathUtil {
        public static int add(int a, int b) {
            return a + b;
        }
    }

    public static class WalletService {
        private final String prefix;
        private final int retries;
        public int calls;

        public WalletService() {
            this.prefix = "default";
            this.retries = 0;
        }

        public WalletService(String prefix) {
            this.prefix = prefix;
            this.retries = 0;
        }

        public WalletService(String prefix, int retries) {
            this.prefix = prefix;
            this.retries = retries;
        }

        public String deposit(String user, long amount) {
            calls++;
            return prefix + ":" + user + ":" + amount + ":" + retries;
        }
    }

    public static class OnlyArgCtor {
        private final String name;

        public OnlyArgCtor(String name) {
            this.name = name;
        }

        public String ping() {
            return name;
        }
    }

    public static class OverloadedCtor {
        private final String which;

        public OverloadedCtor(int n) {
            this.which = "int:" + n;
        }

        public OverloadedCtor(String s) {
            this.which = "string:" + s;
        }

        public String ping() {
            return which;
        }
    }

    public static class ExplodingCtor {
        public ExplodingCtor(String why) {
            throw new IllegalStateException("boom: " + why);
        }

        public String ping() {
            return "pong";
        }
    }

    public interface PaymentGateway {
        String charge(long amount);
    }

    public static class WalletDepositConsumer {
        public String onWalletDeposit(ConsumerRecord<String, OrderEvent> record,
                                      Acknowledgment ack) {
            ack.acknowledge();
            return record.topic() + ":" + record.partition() + ":" + record.offset()
                    + ":" + record.value().orderId;
        }

        public String onDepositFailAfterAck(ConsumerRecord<String, OrderEvent> record,
                                            Acknowledgment ack) {
            ack.acknowledge();
            throw new IllegalStateException("business failed after ack");
        }

        public String acceptGateway(PaymentGateway gateway) {
            return gateway.charge(10L);
        }
    }

    public static class ContextProbe {
        public static String containsWallet(ApplicationContext context) {
            return String.valueOf(context.containsBean("walletService"));
        }
    }
}
