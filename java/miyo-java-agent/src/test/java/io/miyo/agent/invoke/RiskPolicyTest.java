package io.miyo.agent.invoke;

import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import java.lang.annotation.Retention;
import java.lang.annotation.RetentionPolicy;
import java.lang.reflect.Method;
import java.util.List;

import org.junit.Test;

/**
 * 危险操作分类（任务五提醒）：支付 / 退款 / MQ 确认 / MQ 发送 / 数据库写入 /
 * 文件 / HTTP / 破坏性动词。
 */
public class RiskPolicyTest {

    @Retention(RetentionPolicy.RUNTIME)
    @interface Transactional {
    }

    @SuppressWarnings("unused")
    public static class WalletConsumer {
        public String onWalletDeposit() {
            return "";
        }

        public void acknowledge() {
        }

        public void payOrder() {
        }

        public void refundOrder() {
        }

        public void publishEvent() {
        }

        public void uploadFile() {
        }

        public void callRemoteHttp() {
        }

        public void deleteUser() {
        }
    }

    @SuppressWarnings("unused")
    public static class OrderRepository {
        @Transactional
        public void saveOrder() {
        }

        public String selectById() {
            return "";
        }
    }

    private static List<String> categories(Class<?> owner, String methodName) throws Exception {
        Method method = owner.getDeclaredMethod(methodName);
        return RiskPolicy.riskCategories(owner, method);
    }

    @Test
    public void walletDepositIsFlaggedAsPayment() throws Exception {
        assertTrue(categories(WalletConsumer.class, "onWalletDeposit").contains("payment"));
    }

    @Test
    public void acknowledgeIsFlaggedAsMqAck() throws Exception {
        assertTrue(categories(WalletConsumer.class, "acknowledge").contains("mq_ack"));
    }

    @Test
    public void paymentAndRefundAreSeparateCategories() throws Exception {
        List<String> pay = categories(WalletConsumer.class, "payOrder");
        assertTrue(pay.contains("payment"));
        assertFalse(pay.contains("refund"));
        List<String> refund = categories(WalletConsumer.class, "refundOrder");
        assertTrue(refund.contains("refund"));
    }

    @Test
    public void publishIsMqPublish() throws Exception {
        assertTrue(categories(WalletConsumer.class, "publishEvent").contains("mq_publish"));
    }

    @Test
    public void repositoryWriteIsDbWriteButReadIsNot() throws Exception {
        assertTrue(categories(OrderRepository.class, "saveOrder").contains("db_write"));
        assertFalse(categories(OrderRepository.class, "selectById").contains("db_write"));
    }

    @Test
    public void fileHttpDestructiveCategories() throws Exception {
        assertTrue(categories(WalletConsumer.class, "uploadFile").contains("file"));
        assertTrue(categories(WalletConsumer.class, "callRemoteHttp").contains("http"));
        assertTrue(categories(WalletConsumer.class, "deleteUser").contains("destructive"));
    }
}
