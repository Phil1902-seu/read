package com.read.corerust

import org.junit.Assert.assertEquals
import org.junit.Test

class CoreBindingTest {
    @Test
    fun callsRustFingerprintThroughUniFFI() {
        assertEquals(
            "rf1:7:e05a9be7d221df7dfb08b274acc7cbc63d96c15b7b0674df55b8e4bb86433a50",
            fingerprintBytes("Read M0".encodeToByteArray()),
        )
    }
}
