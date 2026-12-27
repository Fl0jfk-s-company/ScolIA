package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Campagnes de rendez-vous (AG5) et « Mes réunions » (AG7), socle 19. */
class CampagnesRdvReunionsTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private fun creneau(id: String, hote: String, libre: Boolean, pris: String? = null) =
        CreneauCampagne(id, hote, "M. Sol", null, "presentiel", "2027-01-12T16:00:00Z", "2027-01-12T16:10:00Z", libre, pris)

    @Test
    fun creneaux_par_hote_reservation_et_attente() {
        val g = CampagnesRdv.parHote(
            listOf(creneau("1", "a", true), creneau("2", "b", false), creneau("3", "a", false), creneau("4", "c", true, "r"), creneau("5", "c", true)),
        )
        assertEquals(listOf("a", "b", "c"), g.map { it.hoteUserId })
        assertEquals(listOf("1"), g[0].reservables.map { it.id })
        assertFalse(g[0].attentePossible)
        assertTrue(g[1].attentePossible)
        assertTrue(g[2].pris && g[2].reservables.isEmpty() && !g[2].attentePossible)
    }

    @Test
    fun appels_des_campagnes() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /agenda/campagnes-ouvertes?eleve_id=e" to ReponseHttp(200, """[{"id":"c","nom":"Rentrée","duree_min":10,"fermeture_le":null}]"""),
                "GET /agenda/campagnes/c/creneaux?eleve_id=e" to ReponseHttp(200, """[{"id":"s","hote_user_id":"h","hote_nom":"M. Sol","salle_libelle":null,"modalite":"visio","debut":"2027-01-12T16:00:00Z","fin":"2027-01-12T16:10:00Z","libre":true,"deja_reserve_rdv_id":null}]"""),
                "POST /agenda/campagne-creneaux/s/reserver" to ReponseHttp(200, "{}"),
                "POST /agenda/campagnes/c/attente" to ReponseHttp(200, "{}"),
            ),
        )
        assertEquals("Rentrée", client(s).campagnesOuvertes("e").single().nom)
        assertTrue(client(s).creneauxCampagne("c", "e").single().libre)
        client(s).reserverCreneauCampagne("s", "e", "k1")
        assertEquals("""{"eleve_id":"e"}""", s.recues.last().corps)
        assertEquals("k1", s.recues.last().entetes["Idempotency-Key"])
        client(s).inscrireAttenteCampagne("c", "h", "e")
        assertEquals("""{"hote_user_id":"h","eleve_id":"e"}""", s.recues.last().corps)
    }

    @Test
    fun reunions_pour_le_personnel_seulement() {
        assertTrue(Capacites.espacePour(me("prof"), emptyList()).contient(Reunions.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(Reunions.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(Reunions.MODULE))
    }

    @Test
    fun convocation_emargement_et_compte_rendu() = runTest {
        val detail = """{"id":"r","evenement_id":"v","type_reunion":"equipe","titre":"Équipe","jour":"2027-01-12","heure_debut":"17:00:00","heure_fin":"18:00:00","lieu":null,"statut_evenement":"publie","motif_annulation":null,"organisateur_nom":"Mme Roy","secretaire_nom":null,"convoquee_le":"2027-01-05T09:00:00.123456Z","compte_rendu":"brouillon","compte_rendu_diffuse_le":null,"version":1,"points":[{"intitule":"Rentrée","nature":"vote","rapporteur_user_id":null,"rapporteur_nom":null,"duree_min":15}],"participants":[],"suites":[],"je_suis_organisateur":false,"je_peux_rediger":false,"je_peux_emarger":true,"ma_presence":null,"nb_destinataires":3}"""
        val s = FauxServeur(
            mapOf(
                "GET /agenda/reunions" to ReponseHttp(200, """{"reunions":[{"id":"r","evenement_id":"v","type_reunion":"equipe","titre":"Équipe","jour":"2027-01-12","heure_debut":null,"etat":"convoquee"}],"mes_suites":[],"peut_creer":false}"""),
                "GET /agenda/reunions/r" to ReponseHttp(200, detail),
                "POST /agenda/reunions/r/emarger" to ReponseHttp(200, detail),
            ),
        )
        assertEquals("convoquee", client(s).mesReunions().reunions.single().etat)
        val d = client(s).reunion("r")
        assertNotNull(Reunions.convocation(d))
        assertNull(Reunions.compteRenduDiffuse(d))
        assertTrue(Reunions.peutSigner(d))
        assertFalse(Reunions.peutSigner(d.copy(maPresence = "present")))
        assertTrue(Reunions.quand(d.jour, d.heureDebut, d.heureFin).endsWith("17h00–18h00"))
        assertEquals("Rentrée (Vote), 15 min", Reunions.point(d.points.single()))
        client(s).emargerReunion("r", "k2")
        assertEquals("k2", s.recues.last().entetes["Idempotency-Key"])
    }
}
