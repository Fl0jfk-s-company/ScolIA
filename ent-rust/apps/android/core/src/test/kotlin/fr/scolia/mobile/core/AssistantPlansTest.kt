package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals

class AssistantPlansTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun le_plan_se_lit_et_dit_ou_l_on_en_est() = runTest {
        val j = """{"id":"p","termine":false,"prochaine":2,"etapes":[{"rang":1,"commande_code":"message.envoyer_brouillon","etat":"executee"},{"rang":2,"commande_code":"message.envoyer_brouillon","etat":"preparee","brouillon_id":"c"}]}"""
        val p = client(FauxServeur(mapOf("GET /ia/plans/p" to ReponseHttp(200, j)))).planIa("p")
        assertEquals("1 message envoyé sur 2", PlansIa.avancement(p))
        assertEquals("c", PlansIa.courante(p)?.brouillonId)
        assertEquals("Carte à confirmer", PlansIa.libelleEtape(p.etapes[1].etat))
    }

    @Test
    fun preparer_une_etape_passe_par_un_brouillon_de_messagerie() = runTest {
        val s = FauxServeur(
            mapOf(
                "POST /messagerie/brouillons" to ReponseHttp(201, """{"id":"b1"}"""),
                "POST /ia/plans/p/etapes/1/preparer" to ReponseHttp(200, """{"brouillon_id":"carte"}"""),
            ),
        )
        assertEquals("carte", client(s).preparerEtapeIa("p", 1, "f", "Bonjour"))
    }
}
