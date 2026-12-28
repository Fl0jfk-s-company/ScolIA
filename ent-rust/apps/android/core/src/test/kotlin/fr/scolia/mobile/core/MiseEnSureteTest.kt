package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.ZoneId
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Accueil et sûreté (socle 14, AC4a) : alerte de mise en sûreté. */
class MiseEnSureteTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private val alerte = """{"id":"a1","kind":"incendie","exercice":false,"declenchee_le":"2027-03-08T09:00:00Z","levee_le":null}"""

    @Test
    fun module_pour_qui_a_le_droit_d_alerte_sur_l_etablissement() {
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("accueil.alerte", "etablissement"))).contient(MiseEnSurete.MODULE))
        assertFalse(Capacites.espacePour(me("direction"), listOf(Droit("accueil.alerte", "mes_classes"))).contient(MiseEnSurete.MODULE))
        assertFalse(Capacites.espacePour(me("accueil"), listOf(Droit("accueil.visiteurs", "etablissement"))).contient(MiseEnSurete.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(MiseEnSurete.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(MiseEnSurete.MODULE))
    }

    @Test
    fun reelle_et_exercice_ne_se_confondent_pas() {
        val reelle = DeclencherAlerteBody("incendie", false)
        val exo = DeclencherAlerteBody("incendie", true)
        assertTrue(MiseEnSurete.questionDeclencher(reelle).contains("alerte réelle"))
        assertTrue(MiseEnSurete.questionDeclencher(exo).contains("exercice"))
        assertTrue(MiseEnSurete.avertissementDeclencher(reelle).contains("ne prévient personne"))
        assertTrue(MiseEnSurete.avertissementDeclencher(exo).contains("Personne n'est prévenu"))
        assertEquals("Alerte réelle : incendie", MiseEnSurete.titre(AlerteSurete("a", "incendie", false, "x")))
        assertEquals("Exercice : évacuation", MiseEnSurete.titre(AlerteSurete("a", "evacuation", true, "x")))
        assertTrue(MiseEnSurete.intentionDeclencher(reelle) != MiseEnSurete.intentionDeclencher(exo))
    }

    @Test
    fun pas_d_alerte_ouverte_se_lit_comme_null() = runTest {
        val s = FauxServeur(mapOf("GET /accueil/alerte" to ReponseHttp(200, "null")))
        assertNull(client(s).alerteOuverte())
        val s2 = FauxServeur(mapOf("GET /accueil/alerte" to ReponseHttp(200, alerte)))
        assertEquals("a1", client(s2).alerteOuverte()?.id)
    }

    @Test
    fun declencher_envoie_le_corps_et_la_cle() = runTest {
        val s = FauxServeur(mapOf("POST /accueil/alerte" to ReponseHttp(201, alerte)))
        client(s).declencherAlerte(DeclencherAlerteBody("incendie", true), "k1")
        val r = s.recues.single()
        assertTrue(r.corps!!.contains("\"kind\":\"incendie\"") && r.corps!!.contains("\"exercice\":true"))
        assertEquals("k1", r.entetes["Idempotency-Key"])
    }

    @Test
    fun pointer_envoie_l_eleve_et_le_statut_sans_lire_de_corps() = runTest {
        val s = FauxServeur(mapOf("POST /accueil/alerte/pointages" to ReponseHttp(201, "")))
        client(s).pointerAlerte(PointageAlerteBody("e1", "manquant"), "k2")
        val r = s.recues.single()
        assertTrue(r.corps!!.contains("\"eleve_id\":\"e1\"") && r.corps!!.contains("\"statut\":\"manquant\""))
    }

    @Test
    fun la_confirmation_apres_declenchement() = runTest {
        val s = FauxServeur(mapOf("POST /accueil/alerte/a1/confirmer" to ReponseHttp(204, "")))
        client(s).confirmerAlerte("a1", "preuve-passkey:abc")
        assertEquals("""{"confirmation":"preuve-passkey:abc"}""", s.recues.single().corps)
    }

    @Test
    fun resume_et_noms() {
        val p = PresentsAlerte("t", AlerteSurete("a", "incendie", false, "x"), 212, 18, 1, 150, listOf("aaaaaaaa-bbbb", "c"))
        assertEquals("212 élèves en classe, 18 internes, 1 visiteur · 150 pointés en sécurité · 2 à chercher", MiseEnSurete.resume(p))
        assertEquals("Élève (réf. aaaaaaaa)", MiseEnSurete.nomOuReference("aaaaaaaa-bbbb", null))
        assertEquals("Léa Martin", MiseEnSurete.nomOuReference("x", "Léa Martin"))
        assertEquals("09:05", MiseEnSurete.heure("2027-03-08T08:05:00Z", ZoneId.of("Europe/Paris")))
    }

    @Test
    fun heure_avec_fractions_de_seconde_et_champ_exercice_obligatoire() = runTest {
        assertEquals("09:00", MiseEnSurete.heure("2027-03-08T08:00:00.123456Z", ZoneId.of("Europe/Paris")))
        val s = FauxServeur(mapOf("GET /accueil/alerte" to ReponseHttp(200, """{"id":"a1","kind":"incendie","declenchee_le":"2027-03-08T09:00:00Z"}""")))
        assertTrue(runCatching { client(s).alerteOuverte() }.isFailure, "un champ exercice absent ne se lit jamais « alerte réelle »")
    }

    @Test
    fun liste_vide_ne_rassure_que_si_l_appel_est_fait() {
        val a = AlerteSurete("a", "incendie", false, "x")
        assertTrue(MiseEnSurete.messageListeVide(PresentsAlerte("t", a, 200, 0, 0, 200, emptyList())).startsWith("Personne à chercher"))
        assertTrue(MiseEnSurete.messageListeVide(PresentsAlerte("t", a, 0, 0, 2, 0, emptyList())).startsWith("Aucun élève compté"))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "mise_en_surete",
            mapOf(
                "alerte_ouverte" to { c -> c.alerteOuverte() },
                "declencher" to { c -> c.declencherAlerte(DeclencherAlerteBody("confinement", true)) },
                "lever" to { c -> c.leverAlerte("00000000-0000-4000-8000-000000000001") },
                "presents" to { c -> c.presentsAlerte() },
                "confirmer" to { c -> c.confirmerAlerte("00000000-0000-4000-8000-000000000001", "p") },
            ),
        )
    }
}
