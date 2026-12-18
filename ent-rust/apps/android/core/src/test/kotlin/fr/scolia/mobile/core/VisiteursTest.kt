package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import java.time.ZoneId
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Accueil, registre des visiteurs (socle 14, lot AC7) : arrivée, départ, visiteurs présents. */
class VisiteursTest {
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    @Test
    fun module_pour_le_personnel_qui_tient_le_registre() {
        val accueil = Capacites.espacePour(me("accueil"), listOf(Droit("accueil.visiteurs", "etablissement")))
        assertTrue(accueil.contient(Visiteurs.MODULE))
        assertEquals(Module.PROFIL, accueil.modules.last())
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(Visiteurs.MODULE))
        assertFalse(Capacites.espacePour(me("accueil"), listOf(Droit("accueil.visiteurs", "mes_classes"))).contient(Visiteurs.MODULE))
        // Le droit de relire le registre ou de remettre un élève n'ouvre pas ce module.
        assertFalse(Capacites.espacePour(me("direction"), listOf(Droit("accueil.registre", "etablissement"))).contient(Visiteurs.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(Visiteurs.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(Visiteurs.MODULE))
    }

    @Test
    fun memes_bornes_que_le_serveur() {
        assertTrue(Visiteurs.erreurNom("  ") != null)
        assertNull(Visiteurs.erreurNom("Nguyễn"))
        assertNull(Visiteurs.erreurNom("x".repeat(100)))
        assertTrue(Visiteurs.erreurNom("x".repeat(101)) != null)
        assertTrue(Visiteurs.erreurPrenom("") != null)
        assertNull(Visiteurs.erreurOrganisme(""))
        assertTrue(Visiteurs.erreurOrganisme("o".repeat(121)) != null)
        assertTrue(Visiteurs.erreurService("") != null)
        assertNull(Visiteurs.erreurService("Secrétariat"))
        assertTrue(Visiteurs.erreurService("s".repeat(81)) != null)
        assertNull(Visiteurs.erreurBadge(""))
        assertNull(Visiteurs.erreurBadge("V-12 b"))
        assertTrue(Visiteurs.erreurBadge("é12") != null)
        assertTrue(Visiteurs.erreurBadge("1".repeat(21)) != null)
        assertEquals(0, Visiteurs.accompagnants(""))
        assertEquals(50, Visiteurs.accompagnants(" 50 "))
        assertNull(Visiteurs.accompagnants("51"))
        assertNull(Visiteurs.accompagnants("-1"))
        assertNull(Visiteurs.accompagnants("deux"))
    }

    @Test
    fun corps_et_intention() {
        val c = Visiteurs.corps(" Weasley ", "Arthur\t", "  ", "rendez_vous", " Secrétariat ", " ", true, "2")
        assertEquals(
            ArriveeVisiteurBody("Weasley", "Arthur", null, "rendez_vous", "Secrétariat", null, true, 2),
            c,
        )
        val json = Json { explicitNulls = false; encodeDefaults = true }
        val o = json.parseToJsonElement(json.encodeToString(ArriveeVisiteurBody.serializer(), c)).jsonObject
        assertEquals(setOf("nom", "prenom", "motif", "service_visite", "piece_verifiee", "nb_accompagnants"), o.keys, "vides : non envoyés")
        assertEquals(Visiteurs.intention(c), Visiteurs.intention(Visiteurs.corps("Weasley", "Arthur", "", "rendez_vous", "Secrétariat", "", true, "2")))
        assertNotEquals(Visiteurs.intention(c), Visiteurs.intention(Visiteurs.corps("Weasley", "Arthur", "", "parent", "Secrétariat", "", true, "2")))
        assertNotEquals(Visiteurs.intentionDepart("a"), Visiteurs.intentionDepart("b"))
        assertTrue(Visiteurs.MESSAGE_COUPURE.contains("peut-être"))
    }

    @Test
    fun affichage() {
        val v = VisiteAccueil(
            id = "v1", nom = "Weasley", prenom = "Arthur", motif = "parent", serviceVisite = "Direction",
            badgeNumero = "V-12", nbAccompagnants = 2, arriveeLe = "2027-03-01T08:05:00Z",
        )
        assertEquals("Arthur Weasley", Visiteurs.identite(v))
        assertEquals("Parent · pour Direction · +2 accompagnants · badge V-12", Visiteurs.detail(v))
        assertEquals("Visiteur anonymisé", Visiteurs.identite(v.copy(nom = null, prenom = null, anonymisee = true)))
        assertEquals("09:05", Visiteurs.heure(v.arriveeLe, ZoneId.of("Europe/Paris")))
        assertEquals("pas une date", Visiteurs.heure("pas une date"))
        assertEquals("Visite officielle", Visiteurs.libelleMotif("officiel"))
        assertEquals("inconnu", Visiteurs.libelleMotif("inconnu"))
        assertEquals(9, Visiteurs.MOTIFS.size)
    }

    @Test
    fun presents_arrivee_et_depart_appellent_les_bonnes_routes() = runTest {
        val visite = """{"id":"v1","nom":"Weasley","prenom":"Arthur","organisme":null,"motif":"parent","visite_user_id":null,
            "service_visite":"Direction","badge_numero":null,"piece_verifiee":true,"nb_accompagnants":0,
            "arrivee_le":"2027-03-01T08:05:00Z","depart_le":null,"anonymisee":false}"""
        val s = FauxServeur(
            mapOf(
                "GET /accueil/visites/presents" to ReponseHttp(
                    200,
                    """{"produite_le":"2027-03-01T08:10:00Z","personnes":1,"visites":[$visite],"depart_non_enregistre":[]}""",
                ),
                "POST /accueil/visites" to ReponseHttp(201, visite),
                "POST /accueil/visites/v%2F1/depart" to ReponseHttp(200, visite.replace("\"depart_le\":null", "\"depart_le\":\"2027-03-01T09:00:00Z\"")),
            ),
        )
        val c = ApiClient(FauxServeur.BASE, s, { "jeton" }, appli = "android/1.0.0 (build 1)", nouvelleCle = { "cle-1" })
        val p = c.visiteursPresents()
        assertEquals(1, p.personnes)
        assertEquals("v1", p.visites.single().id)
        val a = c.enregistrerArrivee(Visiteurs.corps("Weasley", "Arthur", "", "parent", "Direction", "", true, ""))
        assertEquals("v1", a.id)
        assertEquals("cle-1", s.recues.last().entetes["Idempotency-Key"])
        val d = c.enregistrerDepart("v/1")
        assertEquals("2027-03-01T09:00:00Z", d.departLe)
        assertEquals("{}", s.recues.last().corps)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "visiteurs",
            mapOf(
                "arrivee" to { c -> c.enregistrerArrivee(Visiteurs.corps("Weasley", "Arthur", "", "parent", "Direction", "", true, "")) },
                "presents" to { c -> c.visiteursPresents() },
                "depart" to { c -> c.enregistrerDepart("v1") },
            ),
        )
    }
}
