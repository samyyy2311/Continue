package org.continueapp.android

import kotlinx.coroutines.runBlocking
import org.continueapp.bridge.ContinueCoreBridge
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class AppUnitTest {
    private lateinit var bridge: ContinueCoreBridge

    @Before
    fun setUp() {
        bridge = ContinueCoreBridge.mock()
        bridge.initCore(":memory:")
    }

    @Test
    fun appInitializationLoadsDeviceIdentity() {
        val fingerprint = bridge.getDeviceFingerprint()
        val spki = bridge.getDeviceSpkiHash()

        assertNotNull(fingerprint)
        assertTrue(fingerprint.isNotEmpty())
        assertNotNull(spki)
        assertTrue(spki.isNotEmpty())
    }

    @Test
    fun appPairingFlowAddsPeer() {
        val peer = bridge.pairFromQr("continue://pair?endpoint=192.168.1.10:41235")

        assertNotNull(peer)
        val peers = bridge.listTrustedPeers()
        assertEquals(1, peers.size)
        assertEquals(peer.fingerprint, peers[0].fingerprint)

        val removed = bridge.removeTrustedPeer(peer.fingerprint)
        assertTrue(removed)
        assertEquals(0, bridge.listTrustedPeers().size)
    }

    @Test
    fun connectionCheckKeepsTheReasonUntilConnected() =
        runBlocking {
            val peer = bridge.pairFromQr("continue://pair?endpoint=192.168.1.10:41235")
            val checks = ConnectionChecks(bridge)

            assertEquals(null, checks.check(peer.fingerprint))
            assertTrue(peer.fingerprint in checks.results)

            bridge.connectToPeer(peer.fingerprint, "192.168.1.10:41235")
            checks.checkStuck(listOf(peer), setOf(peer.fingerprint))
            assertFalse(peer.fingerprint in checks.results)
        }
}
