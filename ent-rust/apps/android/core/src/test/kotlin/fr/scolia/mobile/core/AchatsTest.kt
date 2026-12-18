package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Réceptions d'achats mobile (socle 48, CG-M1) : décodage du JSON du serveur, requêtes émises, règles d'écran, droits. */
class AchatsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    @Test
    fun la_reception_complete_reprend_le_reste_a_recevoir() = runTest {
        val s = FauxServeur(mapOf(
            "GET /comptabilite/achats/commandes?etat=emise" to ReponseHttp(200,
                """[{"id":"c1","numero":"BC-1","fournisseur_id":"f","fournisseur_numero":"F1","fournisseur_nom":"Papeterie","objet":"Ramettes","etat":"emise","total_ttc_centimes":15005,"depassement":false}]"""),
            "GET /comptabilite/achats/commandes/c1" to ReponseHttp(200,
                """{"commande":{"id":"c1","numero":"BC-1","fournisseur_nom":"Papeterie","objet":"Ramettes","etat":"partielle","total_ttc_centimes":15005},
                   "lignes":[{"id":"l1","designation":"Ramette","quantite":10,"unite":"u","reste_a_recevoir":4},{"id":"l2","designation":"Stylos","quantite":5,"unite":"u","reste_a_recevoir":0}],"demandes":[],"engagements":[],"receptions":[]}"""),
            "POST /comptabilite/achats/commandes/c1/receptions" to ReponseHttp(201, """{"reception":{"id":"r"},"commande_etat":"recue","alertes":[]}"""),
        ))
        val c = client(s)
        assertTrue(Achats.receptionnable(c.commandesAchats("emise").single()))
        val d = c.detailCommandeAchat("c1")
        val corps = Achats.receptionComplete(d, "2026-12-18")!!
        assertEquals(listOf("l1"), corps.lignes.map { it.commandeLigneId })
        assertEquals(4, corps.lignes.single().quantiteConforme)
        assertEquals("recue", c.recevoirCommandeAchat("c1", corps, "k9").commandeEtat)
        assertTrue(s.recues.last().corps!!.contains("\"date_reception\":\"2026-12-18\""))
        assertNull(Achats.receptionComplete(DetailCommandeAchat(d.commande, listOf(LigneCommandeAchat("l", "x", resteARecevoir = 0))), "2026-12-18"))
    }

    @Test
    fun les_achats_se_montrent_selon_les_droits() {
        fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("achats.receptionner", "etablissement"))).contient(Achats.MODULE))
        assertFalse(Capacites.espacePour(me("direction"), listOf(Droit("achats.valider", "etablissement"))).contient(Achats.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("absences.lire", "mes_classes"))).contient(Achats.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(Achats.MODULE))
        assertEquals("/comptabilite/achats/", Achats.PREFIXE_CHEMINS)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "receptions_achats",
            mapOf(
                "commandes" to { c -> c.commandesAchats("emise") },
                "detail_commande" to { c -> c.detailCommandeAchat("c1") },
            ),
        )
    }
}
