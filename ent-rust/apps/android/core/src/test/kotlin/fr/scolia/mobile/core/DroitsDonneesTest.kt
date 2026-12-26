package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Mes droits sur mes données (famille, élève) : décodage, tri, choix, corps, droits d'affichage, contrat. */
class DroitsDonneesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val liste = """[
      {"id":"d1","reference":"DRT-1","recue_le":"2026-11-02","echeance_effective":"2026-12-02","etat":"close","avancement":"Close.","droits":["acces"]},
      {"id":"d2","reference":"DRT-2","recue_le":"2026-12-24","echeance_effective":"2027-01-24","prolongee_jusqu_au":"2027-03-24","etat":"en_cours","avancement":"En cours.","droits":["rectification","acces"]}]"""

    @Test
    fun lecture_tri_et_libelles() = runTest {
        val s = FauxServeur(mapOf("GET /rgpd/mes-demandes" to ReponseHttp(200, liste)))
        val l = DroitsDonnees.trier(client(s).mesDemandesDroits())
        assertEquals(listOf("DRT-2", "DRT-1"), l.map { it.reference })  // en cours d'abord
        assertEquals("DRT-2 · En cours", DroitsDonnees.titre(l[0]))
        assertEquals("Rectification, Accès à mes données · reçue le 24/12/2026 · réponse due avant le 24/03/2027", DroitsDonnees.detail(l[0]))
        assertEquals("Accès à mes données · reçue le 02/11/2026 · réponse due avant le 02/12/2026", DroitsDonnees.detail(l[1]))
        assertEquals("inconnu", DroitsDonnees.libelleEtat("inconnu"))
    }

    @Test
    fun choix_et_corps() {
        val eleve = DroitsDonnees.pourQuiEleve("e1")
        assertEquals(listOf("soi_meme", "eleve_mineur"), eleve.map { it.qualite })
        val famille = DroitsDonnees.pourQuiFamille(listOf("e1" to "Léa", "e2" to "Tom"))
        assertEquals(listOf("soi_meme", "titulaire_autorite", "titulaire_autorite"), famille.map { it.qualite })
        assertEquals("personne", famille[0].sujetType)
        assertNull(famille[0].sujetId)
        assertEquals("Pour mon enfant Léa", famille[1].libelle)
        assertEquals("Cochez au moins un droit.", DroitsDonnees.erreur(emptySet()))
        assertNull(DroitsDonnees.erreur(setOf("acces")))
        val c = DroitsDonnees.corps(famille[1], setOf("rectification", "acces", "inconnu"), "  précision \r\n ")
        assertEquals(listOf("acces", "rectification"), c.droits)  // ordre stable, inconnu écarté
        assertEquals("précision", c.perimetreTexte)
        assertNull(DroitsDonnees.corps(famille[0], setOf("acces"), "   ").perimetreTexte)
    }

    @Test
    fun deposer_envoie_le_bon_corps() = runTest {
        val s = FauxServeur(mapOf("POST /rgpd/mes-demandes" to ReponseHttp(201, """{"id":"d3","reference":"DRT-3","etat":"recue"}""")))
        val c = DroitsDonnees.corps(DroitsDonnees.pourQuiFamille(listOf("e1" to "Léa"))[1], setOf("acces"), "")
        val r = client(s).deposerDemandeDroits(c, "k1")
        assertEquals("""{"qualite":"titulaire_autorite","sujet_type":"eleve","sujet_id":"e1","droits":["acces"]}""", s.recues.last().corps)
        assertEquals("Votre demande est enregistrée. Référence : DRT-3.", DroitsDonnees.libelleDeposee(r))
        assertEquals("Votre demande est enregistrée.", DroitsDonnees.libelleDeposee(DemandeDeposee()))
    }

    @Test
    fun intention_suit_la_demande() {
        val a = DroitsDonnees.corps(DroitsDonnees.pourQuiEleve("e1")[0], setOf("acces"), "")
        val b = DroitsDonnees.corps(DroitsDonnees.pourQuiEleve("e1")[0], setOf("acces", "effacement"), "")
        assertNotEquals(DroitsDonnees.intention(a), DroitsDonnees.intention(b))
        assertEquals(DroitsDonnees.intention(a), DroitsDonnees.intention(a.copy()))
        assertTrue(DroitsDonnees.intention(a).startsWith(DroitsDonnees.FAMILLE_INTENTION))
    }

    @Test
    fun le_module_se_montre_aux_familles_et_aux_eleves() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(DroitsDonnees.MODULE))
        assertTrue(Capacites.espacePour(me("eleve"), emptyList()).contient(DroitsDonnees.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(DroitsDonnees.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "droits_donnees",
            mapOf(
                "liste" to { c -> c.mesDemandesDroits() },
                "deposer" to { c -> c.deposerDemandeDroits(DepotDroitsCorps("soi_meme", "personne", null, listOf("acces"))) },
            ),
        )
    }
}
