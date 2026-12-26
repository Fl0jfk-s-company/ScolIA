package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** « Répartition de paiement » (socle 24, famille) : décodage, requêtes émises, règles d'écran, droits, contrat. */
class RepartitionsPaiementTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val liste = """[
      {"groupe_id":"g2","eleve_id":"e2","eleve_prenom":"Zoé","categorie":"restauration","date_effet":"2026-11-01","mes_parts":[{"compte_id":"c1","libelle":"Compte Martin","part_bps":3333,"rang":1}],"autres_payeurs":2},
      {"groupe_id":"g1","eleve_id":"e1","eleve_prenom":"Léa","categorie":"scolarite","date_effet":"2026-10-01","mes_parts":[{"compte_id":"c1","libelle":"Compte Martin","part_bps":5000,"rang":1}],"autres_payeurs":1}]"""

    @Test
    fun lecture_tri_et_phrases() = runTest {
        val s = FauxServeur(mapOf("GET /finances/famille/designations-a-accepter" to ReponseHttp(200, liste)))
        val l = RepartitionsPaiement.trier(client(s).designationsAAccepter())
        assertEquals(listOf("g1", "g2"), l.map { it.groupeId })
        assertEquals("Léa · Scolarité à partir du 01/10/2026", RepartitionsPaiement.titre(l[0]))
        assertEquals("50 %", RepartitionsPaiement.pourcentage(l[0].mesParts[0].partBps))
        assertEquals("33,33 %", RepartitionsPaiement.pourcentage(3333))
        assertEquals("50,5 %", RepartitionsPaiement.pourcentage(5050))
        assertEquals("0,01 %", RepartitionsPaiement.pourcentage(1))
        assertEquals("1 autre payeur est désigné dans cette répartition.", RepartitionsPaiement.phraseAutresPayeurs(1))
        assertEquals("2 autres payeurs sont désignés dans cette répartition.", RepartitionsPaiement.phraseAutresPayeurs(2))
        assertEquals("Vous êtes le seul payeur désigné.", RepartitionsPaiement.phraseAutresPayeurs(0))
        assertEquals("autre chose", RepartitionsPaiement.libelleCategorie("autre_chose"))
    }

    @Test
    fun accepter_et_refuser() = runTest {
        val s = FauxServeur(mapOf(
            "POST /finances/designations/g1/accepter" to ReponseHttp(200, """{"groupe_id":"g1","statut":"en_attente","consequences_proposees":0}"""),
            "POST /finances/designations/g2/refuser" to ReponseHttp(200, """{"groupe_id":"g2","statut":"en_attente","consequences_proposees":0}"""),
        ))
        val c = client(s)
        val r = c.accepterDesignation("g1", "k1")
        assertEquals("en_attente", r.statut)
        assertTrue(RepartitionsPaiement.phraseReponse(true, r.statut).contains("autres payeurs désignés"))
        assertTrue(RepartitionsPaiement.phraseReponse(true, "effective").contains("tous les payeurs ont répondu"))
        c.refuserDesignation("g2", "k2")
        assertEquals("POST", s.recues.last().methode)
        assertEquals("Répartition refusée : rien ne change, le secrétariat est prévenu.", RepartitionsPaiement.phraseReponse(false, "en_attente"))
        assertEquals("repartition-accepter:g1", RepartitionsPaiement.intention("accepter", "g1"))
    }

    @Test
    fun le_module_se_montre_aux_familles_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(RepartitionsPaiement.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(RepartitionsPaiement.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "repartitions_paiement",
            mapOf(
                "liste" to { c -> c.designationsAAccepter() },
                "accepter" to { c -> c.accepterDesignation("g1") },
                "refuser" to { c -> c.refuserDesignation("g1") },
            ),
        )
    }
}
