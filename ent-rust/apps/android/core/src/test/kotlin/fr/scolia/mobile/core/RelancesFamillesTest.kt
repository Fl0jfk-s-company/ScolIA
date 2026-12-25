package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Familles à relancer, côté vie scolaire (socle 12, AS5 mobile). */
class RelancesFamillesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val episodes = """[
      {"absence_id":"a2","eleve_id":"e2","jour_debut":"2027-03-08","jour_fin":"2027-03-09","derniere_etape":"sans_reponse","courrier_en_cours":true},
      {"absence_id":"a1","eleve_id":"e1","jour_debut":"2027-03-01","jour_fin":"2027-03-01","derniere_etape":"","courrier_en_cours":false}]"""

    @Test
    fun module_pour_la_vie_scolaire_avec_le_droit() {
        val droit = listOf(Droit("assiduite.suivre", "etablissement"))
        assertTrue(Capacites.espacePour(me("prof"), droit).contient(MODULE_RELANCES_FAMILLES))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_RELANCES_FAMILLES))
        assertFalse(Capacites.espacePour(me("parent"), droit).contient(MODULE_RELANCES_FAMILLES))
        assertFalse(Capacites.espacePour(me("eleve"), droit).contient(MODULE_RELANCES_FAMILLES))
    }

    @Test
    fun lignes_avec_noms_et_fiche_illisible() = runTest {
        val s = FauxServeur(mapOf(
            "GET /assiduite/relances/sans-reponse" to ReponseHttp(200, episodes),
            "GET /eleves/e1" to ReponseHttp(200, """{"id":"e1","nom":"Martin","prenom":"Luc","status":"actif"}"""),
            "GET /eleves/e2" to ReponseHttp(403, "interdit"),
        ))
        val l = RelancesFamilles.ordonner(client(s).lignesSansReponse())
        assertEquals(listOf("a1", "a2"), l.map { it.episode.absenceId }, "la plus ancienne d'abord")
        assertEquals("Luc Martin", l[0].nom)
        assertEquals("Élève", l[1].nom, "sans droit sur la fiche, aucune erreur ni fuite")
        assertEquals("Le 01/03/2027 · Aucune relance", RelancesFamilles.detail(l[0].episode))
        assertEquals("Du 08/03/2027 au 09/03/2027 · Sans réponse · courrier en cours", RelancesFamilles.detail(l[1].episode))
    }

    @Test
    fun libelles_et_saisie() {
        assertEquals("Téléphone", RelancesFamilles.libelleCanal("telephone"))
        assertEquals("Ne répond pas", RelancesFamilles.libelleIssue("ne_repond_pas"))
        assertEquals("inconnu", RelancesFamilles.libelleCanal("inconnu"))
        assertNull(RelancesFamilles.erreurNote("ok"))
        assertEquals("La note est trop longue.", RelancesFamilles.erreurNote("x".repeat(301)))
        val e = EpisodeSansReponse("a1", "e1", "2027-03-01", "2027-03-01")
        assertEquals(TracerContactBody("e1", "a1", "sms", "sortant", "envoye", "Message envoyé"), RelancesFamilles.corps(e, "sms", "envoye", "  Message envoyé "))
        assertNull(RelancesFamilles.corps(e, "sms", "envoye", "  ").note)
    }

    @Test
    fun trace_d_un_contact() = runTest {
        val s = FauxServeur(mapOf("POST /assiduite/contacts" to ReponseHttp(201, """{"id":"c1","eleve_id":"e1","canal":"sms","sens":"sortant","issue":"envoye"}""")))
        val e = EpisodeSansReponse("a1", "e1", "2027-03-01", "2027-03-01")
        assertEquals("c1", client(s).tracerContact(RelancesFamilles.corps(e, "sms", "envoye", ""), "k1").id)
        val corps = s.recues[0].corps!!
        assertTrue(corps.contains("\"absence_id\":\"a1\"") && corps.contains("\"canal\":\"sms\"") && corps.contains("\"sens\":\"sortant\""))
    }

    @Test
    fun refus_du_serveur_remonte() = runTest {
        val s = FauxServeur(mapOf("GET /assiduite/relances/sans-reponse" to ReponseHttp(403, "interdit")))
        runCatching { client(s).episodesSansReponse() }.let { assertTrue(it.exceptionOrNull() is ErreurApi.Interdit) }
    }
}
