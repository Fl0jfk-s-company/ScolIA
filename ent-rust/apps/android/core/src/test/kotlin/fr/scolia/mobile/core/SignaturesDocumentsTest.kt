package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Signature de documents : décodage, modes proposés, envois. */
class SignaturesDocumentsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val json = """[
      {"signataire_id":"s1","circuit_id":"c1","document_id":"d1","titre":"Attestation","role":"titulaire","echeance":"2027-01-15","modes":["passkey","code_sms","papier"]},
      {"signataire_id":"s2","circuit_id":"c2","document_id":"d2","titre":"Convocation","modes":["guichet","papier"],"champ_futur":1}]"""

    @Test
    fun decode_et_choisit_les_gestes() = runTest {
        val s = FauxServeur(mapOf("GET /signatures/a-signer" to ReponseHttp(200, json)))
        val l = client(s).documentsASigner()
        assertTrue(SignaturesDocuments.parPasskey(l[0]) && SignaturesDocuments.parCode(l[0]))
        assertFalse(SignaturesDocuments.aLEtablissement(l[0]))
        assertTrue(SignaturesDocuments.aLEtablissement(l[1]))
        assertEquals("À signer avant le 15/01/2027", SignaturesDocuments.echeance(l[0]))
        assertEquals(null, SignaturesDocuments.echeance(l[1]))
        assertFalse(SignaturesDocuments.motifValide(" a "))
    }

    @Test
    fun le_code_part_au_format_du_serveur() = runTest {
        val s = FauxServeur(mapOf("POST /signatures/signataires/s1/code/verification" to ReponseHttp(200, """{"circuit_complet":true}""")))
        val f = client(s).signerParCode("s1", "d9", " 123456 ")
        assertTrue(f.circuitComplet)
        assertEquals("Document signé.", SignaturesDocuments.message(f))
    }
}
