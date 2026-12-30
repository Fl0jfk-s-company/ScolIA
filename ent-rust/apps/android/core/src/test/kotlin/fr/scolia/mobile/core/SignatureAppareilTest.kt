package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.security.KeyPairGenerator
import java.security.Signature
import java.security.spec.ECGenParameterSpec
import java.util.Base64
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

private class SignataireJvm : SignataireAppareil {
    val paire = KeyPairGenerator.getInstance("EC").apply { initialize(ECGenParameterSpec("secp256r1")) }.generateKeyPair()
    var presencesDemandees = mutableListOf<Boolean>()
    var refuse = false
    override fun clePublique(): String = cle()
    override fun creerCle(): String = cle()
    private fun cle(): String {
        val pt = (paire.public as java.security.interfaces.ECPublicKey).w
        fun oct(b: java.math.BigInteger) = b.toByteArray().let { if (it.size > 32) it.copyOfRange(it.size - 32, it.size) else ByteArray(32 - it.size) + it }
        return Base64.getUrlEncoder().withoutPadding().encodeToString(byteArrayOf(4) + oct(pt.affineX) + oct(pt.affineY))
    }
    override suspend fun signer(message: ByteArray, presence: Boolean): ByteArray? {
        presencesDemandees += presence
        if (refuse) return null
        return Signature.getInstance("SHA256withECDSA").run { initSign(paire.private); update(message); sign() }
    }
    override fun effacer() {}
}

class SignatureAppareilTest {
    @Test
    fun gestes_sensibles_comme_le_serveur() {
        assertTrue(SignatureAppareil.estGesteSensible("POST", "/comptabilite/achats/lots/abc/valider"))
        assertTrue(SignatureAppareil.estGesteSensible("post", "/paiements/mandats/abc/revocation?x=1"))
        assertTrue(SignatureAppareil.estGesteSensible("POST", "/paie/periodes/x/arreter"))
        assertTrue(SignatureAppareil.estGesteSensible("POST", "/rh/salaries/s1/iban"))
        assertTrue(SignatureAppareil.estGesteSensible("POST", "/comptabilite/fournisseurs/f1/iban"))
        assertFalse(SignatureAppareil.estGesteSensible("GET", "/paiements/mandats/abc"))
        assertFalse(SignatureAppareil.estGesteSensible("POST", "/messages"))
        assertFalse(SignatureAppareil.estGesteSensible("POST", "/comptabilite/achats/lots/abc/autre"))
    }

    @Test
    fun message_au_format_du_serveur() {
        val m = String(SignatureAppareil.message("post", "/x?a=1", ByteArray(0), null, 1800000000, true), Charsets.UTF_8)
        assertEquals(
            "SCOLIA-SIG-1\nPOST\n/x?a=1\ne3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855\n-\n1800000000\n1",
            m,
        )
    }

    @Test
    fun geste_sensible_signe_avec_presence_et_verifiable() = runTest {
        val sig = SignataireJvm()
        val serveur = FauxServeur(mapOf("POST /comptabilite/achats/lots/l1/valider" to ReponseHttp(200, "{}")))
        val client = ApiClient(FauxServeur.BASE, serveur, { "jeton" }, nouvelleCle = { "cle-1" }, signataire = sig, maintenantS = { 1800000000 })
        client.envoyerSansReponse("POST", "/comptabilite/achats/lots/l1/valider", """{"a":1}""")
        val e = serveur.recues.single().entetes[SignatureAppareil.EN_TETE]
        assertNotNull(e)
        assertTrue(e.startsWith("v1; t=1800000000; p=1; s="))
        assertEquals(listOf(true), sig.presencesDemandees)
        val der = Base64.getUrlDecoder().decode(e.substringAfter("s="))
        val attendu = SignatureAppareil.message("POST", "/comptabilite/achats/lots/l1/valider", """{"a":1}""".toByteArray(), "cle-1", 1800000000, true)
        assertTrue(Signature.getInstance("SHA256withECDSA").run { initVerify(sig.paire.public); update(attendu); verify(der) })
    }

    @Test
    fun ecriture_ordinaire_et_lecture_non_signees() = runTest {
        val sig = SignataireJvm()
        val serveur = FauxServeur(mapOf("POST /messages" to ReponseHttp(200, "{}"), "GET /paie/x" to ReponseHttp(200, "{}")))
        val client = ApiClient(FauxServeur.BASE, serveur, { "jeton" }, signataire = sig)
        client.envoyerSansReponse("POST", "/messages", "{}")
        assertTrue(serveur.recues.all { SignatureAppareil.EN_TETE !in it.entetes })
        assertTrue(sig.presencesDemandees.isEmpty())
    }

    @Test
    fun cle_courante_signe_les_requetes_ordinaires_sans_presence() = runTest {
        val sig = object : SignataireAppareil by SignataireJvm() {
            override fun signerCourant(message: ByteArray) = byteArrayOf(1, 2, 3)
        }
        val serveur = FauxServeur(mapOf("POST /messages" to ReponseHttp(200, "{}")))
        val client = ApiClient(FauxServeur.BASE, serveur, { "jeton" }, signataire = sig, maintenantS = { 5 })
        client.envoyerSansReponse("POST", "/messages", "{}")
        assertEquals("v1; t=5; p=0; s=AQID", serveur.recues.single().entetes[SignatureAppareil.EN_TETE])
    }

    @Test
    fun titulaire_qui_refuse_aucune_signature_envoyee() = runTest {
        val sig = SignataireJvm().apply { refuse = true }
        val serveur = FauxServeur(mapOf("POST /paiements/mandats/m1/revocation" to ReponseHttp(403, "{}")))
        val client = ApiClient(FauxServeur.BASE, serveur, { "jeton" }, signataire = sig)
        runCatching { client.envoyerSansReponse("POST", "/paiements/mandats/m1/revocation", "{}") }
        assertNull(serveur.recues.single().entetes[SignatureAppareil.EN_TETE])
    }

    @Test
    fun enrolement_signe_sans_presence() = runTest {
        val sig = SignataireJvm()
        val serveur = FauxServeur(mapOf("POST /mobile/appareils" to ReponseHttp(201, "{}")))
        val client = ApiClient(FauxServeur.BASE, serveur, { "jeton" }, signataire = sig, maintenantS = { 1800000000 })
        client.enrolerAppareil("Pixel", "android")
        val e = serveur.recues.single().entetes[SignatureAppareil.EN_TETE]
        assertNotNull(e)
        assertTrue(e.contains("; p=0; "))
        assertEquals(listOf(false), sig.presencesDemandees)
        assertTrue(serveur.recues.single().corps!!.contains(sig.clePublique()))
    }
}
