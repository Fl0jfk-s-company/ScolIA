package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Conseils de classe mobile (socle 21, EVA-08 / EVA-09) : décodage du JSON du serveur, requêtes émises, règles d'écran, droits. */
class ConseilClasseTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val conseilJson = """{"id":"c1","classe_id":"k1","classe":"3e A","periode_id":"p1","periode_libelle":"Trimestre 1","jour":"2026-12-15","heure":"17:30:00","lieu":"Salle 12","statut":"planifie"}"""

    private val preparationJson = """{"conseil":$conseilJson,"periode":null,"arrondi":"centieme","moyenne_classe":12.4,
        "appreciations_manquantes":2,"appreciations_generales_manquantes":1,"peut_decider":true,
        "eleves":[
          {"eleve_id":"e1","nom":"Martin","prenom":"Léa","moyenne_generale":15.25,"appreciations_manquantes":["Histoire"],"appreciation_generale":"Bon trimestre.",
           "absences":3,"absences_non_justifiees":1,"retards":2,"sanctions":0,
           "decision":{"appreciation":"Bravo","mention":"felicitations","decision_code":"passage","avis_orientation":null,"decided_at":"2026-12-15T17:45:00Z"},
           "voeux":[{"voeu_id":"v1","avis_id":null,"rang":1,"filiere_libelle":"2de GT","avis":null,"motivation":"","reponse_famille":null}]},
          {"eleve_id":"e2","nom":"Durand","prenom":"Hugo","moyenne_generale":null,"appreciations_manquantes":[],"appreciation_generale":null,
           "absences":null,"absences_non_justifiees":null,"retards":null,"sanctions":null,"decision":null,"voeux":[],"champ_futur":true}]}"""

    @Test
    fun la_preparation_se_decode_et_se_resume() = runTest {
        val s = FauxServeur(mapOf(
            "GET /evaluations/conseils" to ReponseHttp(200, "[$conseilJson]"),
            "GET /evaluations/conseils/c1/preparation" to ReponseHttp(200, preparationJson),
        ))
        val c = client(s)
        val l = c.conseilsClasse()
        assertEquals("3e A · Trimestre 1", ConseilClasse.libelleConseil(l.single()))
        assertEquals("15/12/2026 à 17h30 · Salle 12", ConseilClasse.detailConseil(l.single()))
        assertEquals("Planifié", ConseilClasse.libelleStatut("planifie"))
        val p = c.preparationConseil("c1")
        assertTrue(p.peutDecider)
        assertEquals("1 décision sur 2", ConseilClasse.progression(p))
        assertEquals(listOf("2 appréciations de matière manquantes", "1 appréciation générale manquante"), ConseilClasse.alertes(p))
        assertEquals("12,40 / 20", ConseilClasse.libelleMoyenne(p.moyenneClasse))
        val martin = p.eleves[0]
        assertEquals("Martin Léa", ConseilClasse.nomEleve(martin))
        assertEquals("15,25 / 20", ConseilClasse.libelleMoyenne(martin.moyenneGenerale))
        assertEquals("3 absences, dont 1 non justifiée · 2 retards · 0 sanction", ConseilClasse.libelleVieScolaire(martin))
        assertEquals("Passage en classe supérieure · Félicitations", ConseilClasse.libelleDecisionPrise(martin.decision))
        // Non communiqué : rien n'est inventé.
        val durand = p.eleves[1]
        assertNull(ConseilClasse.libelleVieScolaire(durand))
        assertEquals("Pas de moyenne", ConseilClasse.libelleMoyenne(durand.moyenneGenerale))
        assertNull(ConseilClasse.libelleDecisionPrise(durand.decision))
        assertFalse(ConseilClasse.aDecision(durand))
    }

    @Test
    fun un_conseil_tenu_fige_les_decisions_et_un_conseil_annule_ne_se_saisit_pas() {
        fun conseil(statut: String) = ConseilClasseVue(id = "c1", jour = "2026-12-15", statut = statut)
        val sans = EleveConseil("e1", "Durand")
        val avec = EleveConseil("e2", "Martin", decision = DecisionConseilVue(decidedAt = "2026-12-15T17:45:00Z"))
        assertTrue(ConseilClasse.peutSaisirDecision(conseil("planifie"), true, avec))
        assertTrue(ConseilClasse.peutSaisirDecision(conseil("tenu"), true, sans))
        assertFalse(ConseilClasse.peutSaisirDecision(conseil("tenu"), true, avec))
        assertTrue(ConseilClasse.peutDonnerAvis(conseil("tenu"), true))
        assertFalse(ConseilClasse.peutSaisirDecision(conseil("annule"), true, sans))
        assertFalse(ConseilClasse.peutDonnerAvis(conseil("annule"), true))
        assertFalse(ConseilClasse.peutSaisirDecision(conseil("planifie"), false, sans))
    }

    @Test
    fun les_conseils_a_venir_passent_avant_les_passes() {
        fun cv(id: String, jour: String, h: String = "17:00:00") = ConseilClasseVue(id, "3e", null, "T1", jour, h, "", "planifie")
        val t = ConseilClasse.conseilsTries(listOf(cv("vieux", "2026-11-01"), cv("tard", "2026-12-20"), cv("ajd-soir", "2026-12-18", "18:00:00"), cv("ajd-tot", "2026-12-18", "09:00:00"), cv("recent", "2026-12-10")), "2026-12-18")
        assertEquals(listOf("ajd-tot", "ajd-soir", "tard", "recent", "vieux"), t.map { it.id })
    }

    @Test
    fun la_decision_n_envoie_que_ce_que_le_conseil_a_choisi() = runTest {
        // Rien de coché, rien d'écrit : pas de corps (pas de décision par défaut).
        assertNull(ConseilClasse.corpsDecision("e1", "  ", null, null, ""))
        val seule = ConseilClasse.corpsDecision("e1", "", "encouragements", null, "")
        assertNotNull(seule)
        assertNull(seule.decisionCode)
        assertNull(seule.avisOrientation)
        val complete = ConseilClasse.corpsDecision("e1", "  Bon travail ", "felicitations", "passage", " Voie générale ")!!
        assertEquals("Bon travail", complete.appreciation)
        assertEquals("Voie générale", complete.avisOrientation)
        // Codes inconnus du serveur et textes trop longs : refusés avant l'envoi.
        assertNull(ConseilClasse.corpsDecision("e1", "x", "inconnue", null, ""))
        assertNull(ConseilClasse.corpsDecision("e1", "x", null, "inconnue", ""))
        assertNull(ConseilClasse.corpsDecision("e1", "x".repeat(2001), null, null, ""))
        assertNull(ConseilClasse.corpsDecision("e1", "x", null, null, "y".repeat(1001)))
        val s = FauxServeur(mapOf("PUT /evaluations/conseils/c1/decisions" to ReponseHttp(200,
            """{"appreciation":"Bon travail","mention":"felicitations","decision_code":"passage","avis_orientation":"Voie générale","decided_at":"2026-12-15T17:45:00Z"}""")))
        val r = client(s).deciderConseil("c1", complete, "k1")
        assertEquals("Passage en classe supérieure · Félicitations", ConseilClasse.libelleDecisionPrise(r))
        val envoye = s.recues.single().corps!!
        assertTrue(envoye.contains("\"eleve_id\":\"e1\"") && envoye.contains("\"decision_code\":\"passage\"") && envoye.contains("\"mention\":\"felicitations\""))
    }

    @Test
    fun l_avis_sur_un_voeu_exige_un_avis_choisi() = runTest {
        assertNull(ConseilClasse.corpsAvisVoeu("v1", null, "motif"))
        assertNull(ConseilClasse.corpsAvisVoeu("v1", "tres_bien", "motif"))
        assertNull(ConseilClasse.corpsAvisVoeu("v1", "favorable", "m".repeat(1001)))
        val corps = ConseilClasse.corpsAvisVoeu("v1", "favorable", "  Résultats solides. ")!!
        assertEquals("Résultats solides.", corps.motivation)
        val s = FauxServeur(mapOf("PUT /evaluations/conseils/c1/avis-voeux" to ReponseHttp(200,
            """{"voeu_id":"v1","avis_id":"a1","rang":1,"filiere_libelle":"2de GT","avis":"favorable","motivation":"Résultats solides.","reponse_famille":null}""")))
        val r = client(s).avisVoeuConseil("c1", corps, "k2")
        assertEquals("Favorable", ConseilClasse.libelleAvis(r.avis))
        assertTrue(s.recues.single().corps!!.contains("\"voeu_id\":\"v1\""))
    }

    @Test
    fun le_conseil_se_montre_au_personnel_qui_gere_les_conseils() {
        fun me(role: String, eleve: String? = null) = Me("u1", "x@y.fr", "e1", role, eleve)
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("conseils.gerer", "etablissement"))).contient(ConseilClasse.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("notes.lire", "mes_classes"))).contient(ConseilClasse.MODULE))
        assertFalse(Capacites.espacePour(me("eleve", "e9"), listOf(Droit("conseils.gerer", "etablissement"))).contient(ConseilClasse.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(ConseilClasse.MODULE))
        assertEquals("/evaluations/conseils", ConseilClasse.PREFIXE_CHEMINS)
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "conseils_classe",
            mapOf(
                "conseils" to { c -> c.conseilsClasse() },
                "preparation" to { c -> c.preparationConseil("c1") },
                "decision" to { c -> c.deciderConseil("c1", DecisionConseilCorps("e1", "x"), "k") },
                "avis_voeu" to { c -> c.avisVoeuConseil("c1", AvisVoeuCorps("v1", "favorable", "m"), "k") },
            ),
        )
    }
}
