package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Attestations de paiement de la famille (socle 25, P10) : décodage, module famille seulement, libellés. */
class AttestationsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val reponse = """[
      {"id":"a1","numero":"A000007","foyer_id":"f1","type_attestation":"paiement","eleve_id":null,"periode_debut":"2026-09-01","periode_fin":"2026-12-31",
       "total_centimes":30000,"empreinte":"abc","delivre_le":"2026-12-18T10:00:00Z","champ_futur":1,
       "lignes":[{"rang":1,"eleve_id":"e1","eleve_libelle":"Léa","categorie":"cantine","jour":null,"montant_centimes":30000}],"conforme":true},
      {"id":"a0","numero":"A000003","foyer_id":"f1","type_attestation":"frais_garde","periode_debut":"2026-01-01","periode_fin":"2026-06-30",
       "total_centimes":10000,"empreinte":"abd","delivre_le":"2026-07-01T10:00:00Z","lignes":[],"conforme":false}]"""

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_MES_ATTESTATIONS))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_MES_ATTESTATIONS))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("parent"), emptyList()).modules.last())
    }

    @Test
    fun decode_et_libelles() = runTest {
        val s = FauxServeur(mapOf("GET /paiements/mes-attestations" to ReponseHttp(200, reponse)))
        val l = client(s).mesAttestations()
        assertEquals(2, l.size)
        val a = Attestations.ordonnees(l).first()
        assertEquals("A000007", a.numero)
        assertEquals("Attestation de paiement A000007 · 300,00\u00A0€", Attestations.titre(a))
        assertEquals("Du 01/09/2026 au 31/12/2026", Attestations.periode(a))
        assertEquals("Léa · Cantine : 300,00\u00A0€", Attestations.libelleLigne(a.lignes.single()))
        assertNull(Attestations.alerteConformite(a))
        assertTrue(Attestations.alerteConformite(l.first { it.numero == "A000003" })!!.contains("empreinte"))
    }
}
