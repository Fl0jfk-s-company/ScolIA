package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** Ce que j'ai reçu (socle 8, N8 et N14) : décodage, états, ordre, gestes, contrat. */
class AvisRecusTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private fun a(id: String, statut: String = "remis", accuse: Boolean = false, annule: Boolean = false, le: String = "2026-12-26T08:00:00Z", ouvert: String? = null) =
        AvisRecu(id, "Absence constatée", "u2", statut, annule, le, ouvert, listOf("inapp"), accuse)

    @Test
    fun etats_en_clair() {
        assertEquals("Non lu", AvisRecus.etat(a("1")))
        assertEquals("Lu", AvisRecus.etat(a("1", "lu")))
        assertEquals("Lu", AvisRecus.etat(a("1", ouvert = "2026-12-26T09:00:00Z")))
        assertEquals("Pris en compte", AvisRecus.etat(a("1", "accuse")))
        assertEquals("À confirmer : « J'ai pris connaissance »", AvisRecus.etat(a("1", accuse = true)))
        assertEquals("Annulé par l'établissement", AvisRecus.etat(a("1", annule = true, accuse = true)))
    }

    @Test
    fun a_confirmer_d_abord_puis_du_plus_recent() {
        val l = listOf(a("vieux", le = "2026-12-20T00:00:00Z"), a("recent", le = "2026-12-26T00:00:00Z"), a("urgent", accuse = true, le = "2026-12-10T00:00:00Z"))
        assertEquals(listOf("urgent", "recent", "vieux"), AvisRecus.trier(l).map { it.avisId })
        assertEquals(1, AvisRecus.aAccuser(l + a("annule", accuse = true, annule = true)))
    }

    @Test
    fun libelles_de_canaux_et_de_raison() {
        assertEquals("dans l'application, notification du téléphone", AvisRecus.canaux(a("1").copy(canaux = listOf("inapp", "push"))))
        assertEquals("dans l'application", AvisRecus.canaux(a("1").copy(canaux = emptyList())))
        assertTrue(AvisRecus.libelleRaison("responsable_lien_actif").contains("responsable"))
        assertTrue(AvisRecus.libelleRaison("code_inconnu").isNotBlank())
        assertEquals("SMS (prévu), e-mail (envoyé)", AvisRecus.libellesCanaux(PourquoiAvis("x", "y", listOf(CanalAvis("sms", "planifiee"), CanalAvis("email", "transmise")))))
        assertEquals("Aucun envoi", AvisRecus.libellesCanaux(PourquoiAvis("x", "y")))
    }

    @Test
    fun les_gestes_appellent_les_bonnes_routes() = runTest {
        val s = FauxServeur(mapOf(
            "POST /notifications/avis/a1/ouvrir" to ReponseHttp(204, ""),
            "POST /notifications/avis/a1/accuser" to ReponseHttp(204, ""),
            "POST /notifications/tout-lu" to ReponseHttp(200, """{"nombre":2}"""),
        ))
        client(s).ouvrirAvis("a1", "k1")
        client(s).accuserAvis("a1", "k2")
        assertEquals(2L, client(s).toutMarquerLu(null, "k3"))
        assertEquals("""{}""", s.recues.last().corps)
        assertEquals(3, s.recues.size)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "avis_recus",
            mapOf(
                "liste" to { c -> c.mesAvisRecus() },
                "pourquoi" to { c -> c.pourquoiAvis("a1") },
                "tout_lu" to { c -> c.toutMarquerLu() },
            ),
        )
    }
}
