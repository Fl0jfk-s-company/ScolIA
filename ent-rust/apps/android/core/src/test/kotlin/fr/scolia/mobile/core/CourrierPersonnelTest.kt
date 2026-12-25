package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Mon courrier (documents, socle 7, D12). */
class CourrierPersonnelTest {
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private fun courrier(suite: String = "a_traiter", service: String? = "Secrétariat", sensibilite: String = "C2") =
        CourrierRecu("c1", "arrivee", "A-2026-0001", "2026-10-05", "Mairie", "Convention de salle", sensibilite, service, suite)

    @Test
    fun module_seulement_pour_le_personnel_du_courrier() {
        val gere = Capacites.espacePour(me("secretaire"), listOf(Droit("documents.courrier.gerer", "etablissement")))
        assertTrue(gere.contient(CourrierPersonnel.MODULE))
        assertEquals(Module.PROFIL, gere.modules.last())
        assertFalse(Capacites.espacePour(me("secretaire"), emptyList()).contient(CourrierPersonnel.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), listOf(Droit("documents.courrier.gerer", "etablissement"))).contient(CourrierPersonnel.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(CourrierPersonnel.MODULE))
    }

    @Test
    fun lignes_en_clair() {
        assertEquals("A-2026-0001 · Mairie · reçu le 05/10/2026", CourrierPersonnel.titre(courrier()))
        assertEquals("Convention de salle · service : Secrétariat", CourrierPersonnel.detail(courrier()))
        assertEquals("Convention de salle · confidentiel", CourrierPersonnel.detail(courrier(service = null, sensibilite = "C3")))
        assertEquals("illisible", CourrierPersonnel.jour("illisible"))
        assertEquals("À traiter", CourrierPersonnel.libelleSuite("a_traiter"))
        assertEquals("autre", CourrierPersonnel.libelleSuite("autre"))
    }

    @Test
    fun un_courrier_n_avance_que_dans_un_sens() {
        assertTrue(CourrierPersonnel.peutChanger(courrier()))
        assertFalse(CourrierPersonnel.peutChanger(courrier("traite")))
        assertEquals("Marquer traité le courrier A-2026-0001 ? Il ne reviendra pas dans « à traiter ».", CourrierPersonnel.confirmation(courrier(), CourrierPersonnel.Suite.TRAITE))
        assertEquals("courrier-suite:c1:classe", CourrierPersonnel.intention("c1", CourrierPersonnel.Suite.CLASSE))
        assertEquals("""{"suite":"traite"}""", CourrierPersonnel.corps(CourrierPersonnel.Suite.TRAITE))
        assertEquals("Courrier A-2026-0001 : traité.", CourrierPersonnel.resultat(courrier("traite")))
    }

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, { "jeton" }, appli = "android/1.0.0 (build 1)")

    @Test
    fun routes_appelees() = runTest {
        val un = """{"id":"c1","sens":"arrivee","numero":"A-2026-0001","date_courrier":"2026-10-05","correspondant":"Mairie","objet":"x","sensibilite":"C2","document_id":null,"affecte_a_user_id":"u","service":null,"suite":"a_traiter","traite_le":null,"envoi_mode":null,"recommande_numero":null,"ar_document_id":null,"ar_recu_le":null}"""
        val s = FauxServeur(
            mapOf(
                "GET /documents/courrier/mon" to ReponseHttp(200, "[$un]"),
                "GET /documents/courrier/en-retard" to ReponseHttp(200, "[]"),
                "POST /documents/courrier/c1/suite" to ReponseHttp(200, un.replace("a_traiter", "traite")),
            ),
        )
        val c = client(s)
        assertEquals("A-2026-0001", c.monCourrier().single().numero)
        assertTrue(c.courriersEnRetard().isEmpty())
        assertEquals("traite", c.changerSuiteCourrier("c1", CourrierPersonnel.Suite.TRAITE).suite)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "courrier_personnel",
            mapOf(
                "mon_courrier" to { c -> c.monCourrier() },
                "en_retard" to { c -> c.courriersEnRetard() },
                "suite" to { c -> c.changerSuiteCourrier("00000000-0000-0000-0000-000000000001", CourrierPersonnel.Suite.TRAITE) },
            ),
        )
    }
}
