package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Signatures de la famille : PAI (partie, empreinte lue) et carnet. */
class SignaturesFamilleTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val version = VersionDuPai(2, "a_signer", true, "2026-12-01", emptyList(), listOf("medecin", "titulaire"), "sans_nuitee", "emp-2",
        listOf(ConsigneDuPai("ascenseur", "Ascenseur")))
    private fun pai(lecture: String, v: VersionDuPai = version) = PaiDeLEleve("p1", "e1", "a_signer", null, null, null, null, lecture, false, listOf(v))

    @Test
    fun partie_a_signer_selon_la_lecture() {
        assertEquals("titulaire", SignaturesFamille.partieASigner(pai("titulaire"), version))
        assertNull(SignaturesFamille.partieASigner(pai("cercle"), version))
        assertNull(SignaturesFamille.partieASigner(pai("eleve"), version))  // « eleve » absent des manquantes
        assertEquals("eleve", SignaturesFamille.partieASigner(pai("eleve"), version.copy(manquantes = listOf("eleve"))))
        assertNull(SignaturesFamille.partieASigner(pai("titulaire"), version.copy(statut = "en_vigueur")))
        assertNull(SignaturesFamille.partieASigner(pai("titulaire"), version.copy(empreinte = "")))
        assertNull(SignaturesFamille.partieASigner(pai("titulaire"), version.copy(manquantes = listOf("medecin"))))
    }

    @Test
    fun resume_et_intentions() {
        assertEquals(listOf("Sorties sans nuitée", "Ordonnance requise", "Ascenseur"), SignaturesFamille.resume(version))
        assertEquals("pai-signature:p1:v2:titulaire", SignaturesFamille.intentionPai(pai("titulaire"), version, "titulaire"))
        assertTrue(SignaturesFamille.intentionPai(pai("titulaire"), version, "titulaire").startsWith(SignaturesFamille.famillePai(pai("titulaire"))))
        assertEquals("carnet-signature:c1", SignaturesFamille.intentionCarnet("c1"))
    }

    @Test
    fun signer_le_pai_envoie_version_empreinte_partie() = runTest {
        val s = FauxServeur(mapOf("POST /sante/pai-v2/p1/signatures" to ReponseHttp(200, """{"id":"p1","etat":"a_signer","versions":[]}""")))
        val r = client(s).signerPai(pai("titulaire"), version, "titulaire", "k1")
        assertEquals("a_signer", r.etat)
        assertEquals("""{"version":2,"empreinte":"emp-2","partie":"titulaire"}""", s.recues.last().corps)
    }

    @Test
    fun signer_le_carnet() = runTest {
        val s = FauxServeur(mapOf("POST /carnet/c1/signer" to ReponseHttp(200, """{"id":"c1","signe_at":"2026-12-25T10:00:00Z","titre":"x"}""")))
        assertEquals("2026-12-25T10:00:00Z", client(s).signerCarnet("c1", "k2").signeAt)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "signatures_famille",
            mapOf(
                "pai" to { c -> c.signerPai(pai("titulaire"), version, "titulaire") },
                "carnet" to { c -> c.signerCarnet("c1") },
            ),
        )
    }
}
