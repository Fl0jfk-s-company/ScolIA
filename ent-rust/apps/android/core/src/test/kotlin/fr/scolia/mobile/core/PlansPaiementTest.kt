package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** « Plan de paiement » (socle 25, P6b, famille) : décodage, requêtes émises, règles d'écran, droits, contrat. */
class PlansPaiementTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private fun plan(id: String, numero: Int, statut: String) =
        """{"id":"$id","numero":$numero,"foyer_id":"f1","foyer":"Martin","origine":"famille","statut":"$statut","total_centimes":30000,"nb_echeances":3,"texte":"Je m'engage à payer 3 mensualités.","texte_sha256":"abc123","cree_le":"2026-10-01T08:00:00Z","signe_le":null,"motif_cloture":null,"echeances":[{"rang":1,"date_echeance":"2026-11-05","montant_centimes":10000,"manquee_le":null}]}"""

    @Test
    fun lecture_tri_et_statuts() = runTest {
        val s = FauxServeur(mapOf("GET /paiements/mes-plans" to ReponseHttp(200, "[${plan("p1", 1, "refuse")},${plan("p2", 2, "actif")},${plan("p3", 3, "propose")}]")))
        val l = PlansPaiement.visibles(client(s).mesPlansApurement())
        assertEquals(listOf("p3", "p2"), l.map { it.id })  // refusé écarté, le plus récent d'abord
        assertTrue(PlansPaiement.aSigner(l[0]))
        assertFalse(PlansPaiement.aSigner(l[1]))
        assertEquals("Plan proposé : à lire, puis signer ou refuser", PlansPaiement.libelleStatut("propose"))
        assertEquals(10000L, l[0].echeances.single().montantCentimes)
    }

    @Test
    fun saisie_de_la_demande() {
        assertNull(PlansPaiement.saisie(null, "3", "2026-11-05"))
        assertNull(PlansPaiement.saisie("f1", "1", "2026-11-05"))
        assertNull(PlansPaiement.saisie("f1", "37", "2026-11-05"))
        assertNull(PlansPaiement.saisie("f1", "3", "2026-02-30"))
        assertNull(PlansPaiement.saisie("f1", "3", "05/11/2026"))
        assertEquals(DemandePlanSaisie("f1", 36, "2028-02-29"), PlansPaiement.saisie("f1", " 36 ", "2028-02-29"))
        assertNull(PlansPaiement.jourValide("2027-02-29"))
    }

    @Test
    fun demander_signer_refuser() = runTest {
        val s = FauxServeur(mapOf(
            "POST /paiements/mes-plans/demande" to ReponseHttp(201, plan("p9", 9, "demande")),
            "POST /paiements/mes-plans/p3/signature" to ReponseHttp(200, plan("p3", 3, "actif")),
            "POST /paiements/mes-plans/p4/refus" to ReponseHttp(200, plan("p4", 4, "refuse")),
        ))
        val c = client(s)
        assertEquals("p9", c.demanderPlan(DemandePlanSaisie("f1", 3, "2026-11-05"), "k1").id)
        assertEquals("""{"foyer_id":"f1","nb_echeances":3,"premiere_echeance":"2026-11-05"}""", s.recues.last().corps)
        val aSigner = c.mesPlansApurementDepuis(plan("p3", 3, "propose"))
        assertEquals("actif", c.signerPlan(aSigner, "k2").statut)
        assertEquals("""{"texte_sha256":"abc123"}""", s.recues.last().corps)  // l'empreinte du texte lu, jamais recalculée
        assertEquals("refuse", c.refuserPlan("p4", "k3").statut)
        assertEquals("plan-paiement-signer:p3", PlansPaiement.intention("signer", "p3"))
    }

    private fun ApiClient.mesPlansApurementDepuis(json: String): PlanApurement =
        kotlinx.serialization.json.Json { ignoreUnknownKeys = true }.decodeFromString(PlanApurement.serializer(), json)

    @Test
    fun le_module_se_montre_aux_familles_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(PlansPaiement.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(PlansPaiement.MODULE))
        assertFalse(Capacites.espacePour(me("direction"), emptyList()).contient(PlansPaiement.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "plans_paiement",
            mapOf(
                "liste" to { c -> c.mesPlansApurement() },
                "demander" to { c -> c.demanderPlan(DemandePlanSaisie("f1", 3, "2026-11-05")) },
                "signer" to { c -> c.signerPlan(PlanApurement("p1", foyerId = "f1", statut = "propose", texteSha256 = "abc123")) },
                "refuser" to { c -> c.refuserPlan("p1") },
            ),
        )
    }
}
