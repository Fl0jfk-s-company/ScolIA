package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/** Renouvellement de rentrée des accords (socle 18, lot FO8) : décodage du JSON serveur, usages repris, corps et clé. */
class RenouvellementTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val plan = """{"campagne":{"id":"c1","annee_scolaire":2027,"message":"Bonne rentrée.","ouverte_le":"2027-08-02T08:00:00Z","cloturee_le":null},
      "sujets":[{"eleve_id":"e1","prenom":"Léa","accords":[
        {"objet_code":"droit_image","libelle":"Droit à l'image","nature":"consentement","version_courante":2,"version_precedente":1,
         "texte_precedent":"Photos sur le site.","texte":"Photos sur le site et les réseaux.","texte_provisoire":false,"champ_futur":1,
         "usages":[{"code":"site","libelle":"Site","statut":"a_reprendre","ma_decision":true,"decide_le":"2026-10-01T10:00:00Z"},
                   {"code":"presse","libelle":"Presse","statut":"refuse","ma_decision":false,"decide_le":"2026-10-01T10:00:00Z"},
                   {"code":"reseaux","libelle":"Réseaux","statut":"nouveau","ma_decision":null,"decide_le":null}]}]}]}"""

    @Test
    fun decode_le_plan_et_ne_reprend_que_les_accords_expires() = runTest {
        val s = FauxServeur(mapOf("GET /accords/renouvellement" to ReponseHttp(200, plan)))
        val p = client(s).planRenouvellement()
        assertEquals("Bonne rentrée.", p.campagne?.message)
        assertEquals(1, Renouvellement.aRenouveler(p))
        val a = p.sujets[0].accords[0]
        assertEquals("Photos sur le site.", a.textePrecedent)
        // Ni le refus ni l'usage nouveau ne sont repris à la place de la famille.
        assertEquals(listOf("site"), Renouvellement.usagesAReprendre(a))
        assertEquals("Nouveau : à décider", Renouvellement.libelleStatut("nouveau"))
    }

    @Test
    fun le_corps_porte_la_version_lue_et_la_cle_est_stable() = runTest {
        val a = Json { ignoreUnknownKeys = true }.decodeFromString(PlanRenouvellement.serializer(), plan).sujets[0].accords[0]
        val c = Renouvellement.corps(a, "e1")
        assertEquals(ReprendreBody("droit_image", "e1", 2, listOf("site")), c)
        assertEquals("renouvellement:droit_image:e1:2:site", Renouvellement.intention(c))
        val s = FauxServeur(mapOf("POST /accords/renouvellement/reprendre" to ReponseHttp(200, """{"decision_id":"d1","decision":"accorde","qualite":"titulaire","version":2,"usages":[["site",true]]}""")))
        val m = client(s).reprendreChoix(c, cle = "k1")
        assertEquals("accorde", m.decision)
        assertTrue(s.recues.last().corps!!.contains("\"version_vue\":2"))
    }
}
