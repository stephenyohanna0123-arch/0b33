#[cfg(kani)]
mod verification {
    use subscription_vault::compute_cancel_refund_after_fee;

    /// Prove that an earned-fee deduction cannot make the refund exceed funds held.
    #[kani::proof]
    fn cancel_refund_bounded() {
        let balance: i128 = kani::any();
        let earned_fee: i128 = kani::any();
        kani::assume(balance >= 0);
        kani::assume(earned_fee >= 0);

        let refund = compute_cancel_refund_after_fee(balance, earned_fee);

        // Refund remains non-negative and no greater than the prepaid balance.
        assert!(refund >= 0);
        assert!(refund <= balance);
        assert_eq!(refund.saturating_add(earned_fee.min(balance)), balance);
    }

    /// Edge case: zero balance produces zero refund.
    #[kani::proof]
    fn cancel_refund_zero_balance() {
        assert_eq!(compute_cancel_refund_after_fee(0, 0), 0);
        assert_eq!(compute_cancel_refund_after_fee(0, 1), 0);
    }

    /// Edge case: maximum balance does not overflow.
    #[kani::proof]
    fn cancel_refund_max_balance() {
        let refund = compute_cancel_refund_after_fee(i128::MAX, 1);
        assert_eq!(refund, i128::MAX - 1);
    }
}
