package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** « Alerte d'urgence » (socle 8, N10) : décodage, requêtes des deux gestes, règles d'écran, droits, contrat. */
class UrgenceTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val alerte = """{"id":"u1","modele":"confinement","exercice":false,"texte":"ALERTE","statut":"en_cours","suite_de":null,"declenche_le":"2026-12-26T10:00:00Z","clos_le":null,"audience":{"personnels":12,"familles":480,"exclus":2,"non_joignables":5},"remise_simulee":true}"""

    @Test
    fun les_deux_gestes_emettent_les_bonnes_requetes() = runTest {
        val s = FauxServeur(mapOf(
            "POST /notifications/urgence/preparer" to ReponseHttp(200, """{"preparation_id":"p1","modele":"confinement","texte":"EXERCICE — ALERTE","exercice":true,"audience":{"personnels":12,"familles":0,"exclus":0,"non_joignables":0},"remise_simulee":true,"expire_le":"2026-12-26T10:03:00Z"}"""),
            "POST /notifications/urgence/declencher" to ReponseHttp(200, alerte),
            "POST /notifications/urgence/u1/accuser" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        val ap = c.urgencePreparer("confinement", exercice = true, avecFamilles = false, phrase = "  Rendez-vous au gymnase.  ")
        assertTrue(ap.remiseSimulee && ap.exercice)
        val corps = s.recues.last().corps!!
        assertTrue(corps.contains("\"modele\":\"confinement\"") && corps.contains("\"exercice\":true"))
        assertTrue(corps.contains("\"phrase\":\"Rendez-vous au gymnase.\""))
        assertFalse(corps.contains("suite_de"))
        val u = c.urgenceDeclencher(ap.preparationId, "k1")
        assertEquals("u1", u.id)
        assertEquals("""{"preparation_id":"p1"}""", s.recues.last().corps)
        c.accuserAlerteUrgence("u1", "k2")
        assertEquals("""{}""", s.recues.last().corps)
        // Une suite se rattache à l'alerte ; une phrase vide n'est pas envoyée.
        c.urgencePreparer(Urgence.MODELE_FIN, exercice = false, phrase = "   ", suiteDe = "u1")
        val suite = s.recues.last().corps!!
        assertTrue(suite.contains("\"suite_de\":\"u1\""))
        assertFalse(suite.contains("phrase"))
    }

    @Test
    fun la_confirmation_apres_envoi_ne_porte_que_la_preuve() = runTest {
        val s = FauxServeur(mapOf("POST /notifications/urgence/u1/confirmer" to ReponseHttp(204, "")))
        client(s).urgenceConfirmer("u1", "preuve-passkey:abc")
        assertEquals("""{"confirmation":"preuve-passkey:abc"}""", s.recues.single().corps)
        assertEquals("Non confirmé : l'alerte est bien partie.", Urgence.NON_CONFIRMEE)
    }

    @Test
    fun regles_d_ecran() {
        val modeles = listOf(
            ModeleUrgence("confinement", "Confinement", "t", declenchable = true),
            ModeleUrgence("evacuation", "Évacuation", "t", actif = false, declenchable = true),
            ModeleUrgence("fin_alerte", "Fin d'alerte", "t", revisionDue = true),
        )
        assertEquals(listOf("confinement"), Urgence.declenchables(modeles).map { it.code })
        assertEquals(1, Urgence.modelesARevoir(modeles))
        assertEquals("12 personnels, 480 familles ; 2 personnes exclues par une mesure de protection (contact individuel à décider) ; 5 personnes sans moyen de les joindre.",
            Urgence.resumeAudience(AudienceUrgence(12, 480, 2, 5)))
        assertEquals("1 personnel.", Urgence.resumeAudience(AudienceUrgence(personnels = 1)))
        assertEquals("9 sur 12 (75 %)", Urgence.taux(TauxUrgence(12, 9)))
        assertEquals("Aucun", Urgence.taux(TauxUrgence()))
        assertEquals("EXERCICE", Urgence.badge(true))
        assertNull(Urgence.badge(false))
        assertTrue(Urgence.phraseValide("a".repeat(200)))
        assertFalse(Urgence.phraseValide("a".repeat(201)))
        assertTrue(Urgence.phraseRequise(Urgence.MODELE_POINT))
        assertFalse(Urgence.phraseRequise(Urgence.MODELE_FIN))
        assertEquals("Alerte levée", Urgence.libelleStatut("levee"))
        assertTrue(Urgence.SIMULEE.contains("Aucune notification"))
    }

    @Test
    fun un_exercice_ne_se_confond_pas_avec_une_vraie_alerte() {
        assertEquals("EXERCICE", Urgence.badgeEnvoi(true))
        assertEquals("VRAIE ALERTE", Urgence.badgeEnvoi(false))
        assertEquals("Lancer l'exercice", Urgence.boutonConfirmer(true))
        assertEquals("Envoyer une vraie alerte", Urgence.boutonConfirmer(false))
        assertEquals("Exercice terminé", Urgence.libelleStatut("levee", exercice = true))
        assertEquals("Exercice en cours", Urgence.libelleStatut("en_cours", exercice = true))
        val vraie = AlerteUrgence("u1", "confinement", exercice = false, texte = "t", remiseSimulee = false)
        assertEquals("L'alerte est déclenchée.", Urgence.messageApresEnvoi(vraie))
        assertEquals("L'exercice est lancé.", Urgence.messageApresEnvoi(vraie.copy(exercice = true)))
        assertEquals("Le message est enregistré.", Urgence.messageApresEnvoi(vraie.copy(suiteDe = "u0")))
        assertTrue(Urgence.messageApresEnvoi(vraie.copy(remiseSimulee = true)).contains("aucun SMS"))
        assertEquals("Point de situation", Urgence.titreSuite(Urgence.MODELE_POINT))
    }

    @Test
    fun alertes_recues_a_confirmer_d_abord() {
        fun r(id: String, accuse: String? = null, statut: String = "en_cours", le: String) = AlerteRecue(id, "confinement", false, "t", statut, le, accuse)
        val l = listOf(
            r("vieille", accuse = "2026-12-26T10:01:00Z", le = "2026-12-26T10:00:00Z"),
            r("neuve", le = "2026-12-26T12:00:00Z"),
            r("close", statut = "levee", le = "2026-12-26T13:00:00Z"),
        )
        assertEquals(listOf("neuve", "close", "vieille"), Urgence.trierRecues(l).map { it.urgenceId })
        assertEquals(1, Urgence.aConfirmer(l))
        // L'accueil n'affiche que les alertes en cours, celle à confirmer d'abord ; une alerte levée n'y a pas sa place.
        assertEquals(listOf("neuve", "vieille"), Urgence.enCours(l).map { it.urgenceId })
    }

    @Test
    fun le_module_se_montre_selon_les_droits() {
        fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("notifications.urgence.declencher", "etablissement"))).contient(Urgence.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("notifications.avis_voir", "etablissement"))).contient(Urgence.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(Urgence.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "urgence",
            mapOf(
                "modeles" to { c -> c.urgenceModeles() },
                "alertes" to { c -> c.urgenceAlertes() },
                "apercu" to { c -> c.urgencePreparer("confinement", exercice = true) },
                "declencher" to { c -> c.urgenceDeclencher("p1", "k") },
                "suivi" to { c -> c.urgenceSuivi("u1") },
                "mes_alertes" to { c -> c.mesAlertesUrgence() },
                "confirmer" to { c -> c.urgenceConfirmer("u1", "p") },
            ),
        )
    }
}
