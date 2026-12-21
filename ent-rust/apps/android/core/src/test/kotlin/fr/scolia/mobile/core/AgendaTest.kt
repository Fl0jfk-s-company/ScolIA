package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.LocalDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Agenda (socle 19), cahier « à faire » (socle 20), changements d'emploi du temps (socle 10) : décodage et logique d'écran. */
class AgendaTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val vue = """{"du":"2026-12-07","au":"2026-12-20","champ_futur":1,"sources_indisponibles":[{"source":"sorties","raison":"lecture impossible"}],"elements":[
      {"source":"evenements","id":"ev1","titre":"Réunion parents","debut":"2026-12-08T17:00:00Z","fin":"2026-12-08T18:00:00Z","jour":"2026-12-08","jour_fin":"2026-12-08",
       "heure_debut":"18:00:00","heure_fin":"19:00:00","journee_entiere":false,"lieu":"Salle 12","statut":"publie","nature":"reunion_parents","role":"invite","reponse":"en_attente","eleve_id":null},
      {"source":"evenements","id":"ev2","titre":"Journée banalisée","debut":"2026-12-08T00:00:00Z","fin":"2026-12-09T00:00:00Z","jour":"2026-12-08","jour_fin":"2026-12-09",
       "heure_debut":null,"heure_fin":null,"journee_entiere":true,"lieu":null,"statut":"annule","nature":"journee_banalisee","role":"lecteur","reponse":null,"eleve_id":null},
      {"source":"rendez_vous","id":"rv1","titre":"Rendez-vous avec le professeur principal","debut":"2026-12-07T15:30:00Z","fin":"2026-12-07T15:50:00Z","jour":"2026-12-07","jour_fin":"2026-12-07",
       "heure_debut":"16:30:00","heure_fin":"16:50:00","journee_entiere":false,"lieu":null,"statut":"confirme","nature":"rendez_vous","role":"famille","reponse":null,"eleve_id":"e1"}]}"""

    private val detail = """{"id":"ev1","type_code":"reunion_parents","titre":"Réunion parents","description":"Bilan du trimestre","debut":"2026-12-08T17:00:00Z","fin":"2026-12-08T18:00:00Z",
      "jour":"2026-12-08","jour_fin":"2026-12-08","heure_debut":"18:00:00","heure_fin":"19:00:00","journee_entiere":false,"lieu":"Salle 12","confidentialite":"participants",
      "statut":"publie","motif_annulation":null,"serie_id":null,"occurrence_detachee":false,"version":1,"organisateur_user_id":"u9","organisateur_nom":"Mme Durand",
      "je_suis_organisateur":false,"ma_reponse":"oui","participants":null,"nb_oui":3,"nb_non":1,"nb_peut_etre":0,"nb_en_attente":4,
      "coupon":{"question":"Quel créneau ?","choix":["18 h","19 h"],"decompte":null,"mon_choix":2}}"""

    @Test
    fun decode_la_vue_et_classe_par_jour() = runTest {
        val s = FauxServeur(mapOf("GET /agenda?du=2026-12-07&au=2026-12-20&sources=evenements,rendez_vous,edt,calendrier,semaine_etablissement&eleve_id=e1" to ReponseHttp(200, vue)))
        val v = client(s).agenda("2026-12-07", "2026-12-20", "e1")
        assertEquals(3, v.elements.size)
        val jours = AgendaMobile.parJour(v)
        assertEquals(listOf("2026-12-07", "2026-12-08"), jours.map { it.first })
        // Une journée entière passe avant les heures.
        assertEquals(listOf("Journée banalisée", "Réunion parents"), jours[1].second.map { it.titre })
        assertEquals("Non disponible pour le moment : Sortie.", AgendaMobile.sourcesAbsentes(v))
    }

    @Test
    fun lignes_horaires_et_ouverture() {
        val v = Json.decode(vue)
        val reunion = v.elements[0]
        assertEquals("18:00–19:00", AgendaMobile.horaire(reunion))
        assertEquals("18:00–19:00 · Salle 12 · Réponse attendue", AgendaMobile.detailLigne(reunion))
        assertEquals("Du 08/12 au 09/12 · Annulé", AgendaMobile.detailLigne(v.elements[1]))
        assertTrue(AgendaMobile.ouvrable(reunion))
        assertFalse(AgendaMobile.ouvrable(v.elements[2]), "un rendez-vous n'a pas de détail d'événement")
        assertEquals("Rendez-vous", AgendaMobile.libelleNature("rendez_vous"))
        assertEquals("mardi 8 déc.", AgendaMobile.titreJour("2026-12-08"))
        assertEquals("pas une date", AgendaMobile.titreJour("pas une date"))
        assertEquals("2026-12-07" to "2026-12-20", AgendaMobile.plage(LocalDate.of(2026, 12, 7)))
    }

    @Test
    fun repond_a_l_invitation_avec_la_cle_de_l_intention() = runTest {
        val s = FauxServeur(mapOf(
            "GET /agenda/evenements/ev1" to ReponseHttp(200, detail),
            "POST /agenda/evenements/ev1/reponse" to ReponseHttp(200, detail),
            "POST /agenda/evenements/ev1/coupon" to ReponseHttp(200, detail),
        ))
        val c = client(s)
        val e = c.evenementAgenda("ev1")
        assertTrue(AgendaMobile.peutRepondre(e))
        assertEquals("oui", e.maReponse)
        assertEquals(2, e.coupon?.monChoix)
        assertEquals("Mme Durand", e.organisateurNom)
        c.repondreInvitation("ev1", ReponseAgenda.PEUT_ETRE, cle = "k1")
        c.repondreCoupon("ev1", 1, cle = "k2")
        val rep = s.recues.first { it.url.endsWith("/reponse") }
        assertEquals("""{"reponse":"peut_etre"}""", rep.corps)
        assertEquals("k1", rep.entetes["Idempotency-Key"])
        val cou = s.recues.first { it.url.endsWith("/coupon") }
        assertEquals("""{"choix":1}""", cou.corps)
        assertEquals("k2", cou.entetes["Idempotency-Key"])
        assertEquals("agenda-reponse:ev1:peut_etre", AgendaMobile.intentionReponse("ev1", ReponseAgenda.PEUT_ETRE))
    }

    @Test
    fun l_organisateur_et_l_evenement_annule_ne_repondent_pas() {
        val base = Json.decodeDetail(detail)
        assertFalse(AgendaMobile.peutRepondre(base.copy(jeSuisOrganisateur = true)))
        assertFalse(AgendaMobile.peutRepondre(base.copy(statut = "annule")))
        assertFalse(AgendaMobile.peutRepondre(base.copy(maReponse = null)), "non invité : le serveur répondrait 404")
    }

    private val travaux = """[
      {"travail":{"id":"t1","seance_id":null,"classe_id":"c1","groupe_id":null,"cible":"4B","matiere_libelle":"Maths","auteur":"M. Petit","type_travail":"a_faire",
        "titre":"Exercices 3 et 4","consigne":"p. 52","donne_le":"2026-12-03","pour_le":"2026-12-09","duree_estimee_min":75,"rendu_en_ligne":false,"date_limite":null,
        "acceptation_retard":false,"formats_acceptes":[],"version":1,"pieces":[]},"fait":false,"vu":true,"remise":null},
      {"travail":{"id":"t2","matiere_libelle":"Histoire","auteur":"Mme Roux","type_travail":"a_rendre","titre":"Exposé","consigne":"","donne_le":"2026-12-01","pour_le":"2026-12-08",
        "duree_estimee_min":null,"rendu_en_ligne":true,"cible":"4B","version":2,"pieces":[]},"fait":true,"vu":true,"remise":{"id":"r1","statut":"rendu","en_retard":true}}]"""

    @Test
    fun travaux_a_faire_et_marquage_fait() = runTest {
        val s = FauxServeur(mapOf(
            "GET /cahier/agenda?du=2026-12-07&au=2026-12-20" to ReponseHttp(200, travaux),
            "PUT /cahier/travaux/t1/fait" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        val l = AgendaMobile.trier(c.travauxAFaire("2026-12-07", "2026-12-20"))
        assertEquals(listOf("t1", "t2"), l.map { it.travail.id }, "non faits d'abord")
        assertEquals("1 h 15 · M. Petit", AgendaMobile.detailTravail(l[0]))
        assertEquals("À rendre · Mme Roux · Rendu en retard", AgendaMobile.detailTravail(l[1]))
        assertFalse(AgendaMobile.remiseSurLeWeb(l[1]), "déjà rendu")
        c.marquerTravailFait("t1", true, cle = "k3")
        val r = s.recues.first { it.methode == "PUT" }
        assertEquals("""{"fait":true}""", r.corps)
        assertEquals("k3", r.entetes["Idempotency-Key"])
        assertEquals("cahier-fait:t1:true", AgendaMobile.intentionFait("t1", true))
    }

    @Test
    fun changements_d_edt() = runTest {
        val s = FauxServeur(mapOf("GET /eleves/e1/edt/changements?du=2026-12-07&au=2026-12-20" to ReponseHttp(200, """[
          {"creneau_id":"c1","jour":"2026-12-09","nature":"remplacement","matiere_libelle":"Maths","classe":"4B","heure_debut":"08:00:00","heure_fin":"09:00:00","nouvelle_salle":null,
           "remplacant_nom":"M. Lenoir","nouveau_jour":null,"nouvelle_heure_debut":null,"nouvelle_heure_fin":null,"motif_public":null,"enregistre_le":"2026-12-06T10:00:00Z"},
          {"creneau_id":"c2","jour":"2026-12-08","nature":"deplacement","matiere_libelle":"SVT","classe":"4B","heure_debut":"10:00:00","heure_fin":"11:00:00","nouvelle_salle":null,
           "remplacant_nom":null,"nouveau_jour":"2026-12-11","nouvelle_heure_debut":"14:00:00","nouvelle_heure_fin":"15:00:00","motif_public":"Sortie","enregistre_le":"2026-12-06T10:00:00Z"},
          {"creneau_id":"c3","jour":"2026-12-01","nature":"annulation","matiere_libelle":"EPS","classe":"4B","heure_debut":"15:00:00","heure_fin":"16:00:00","enregistre_le":"2026-11-30T10:00:00Z"}]"""),
        ))
        val l = client(s).changementsEdt("e1", "2026-12-07", "2026-12-20")
        val avenir = AgendaMobile.changementsAVenir(l, "2026-12-07")
        assertEquals(listOf("c2", "c1"), avenir.map { it.creneauId })
        assertEquals("Cours déplacé au vendredi 11 déc. à 14:00", AgendaMobile.libelleChangement(avenir[0]))
        assertEquals("10:00–11:00 · SVT · Sortie", AgendaMobile.detailChangement(avenir[0]))
        assertEquals("Cours remplacé par M. Lenoir", AgendaMobile.libelleChangement(avenir[1]))
        assertEquals("Cours annulé", AgendaMobile.libelleChangement(l[2]))
        assertNull(l[2].remplacantNom)
    }

    private object Json {
        private val j = kotlinx.serialization.json.Json { ignoreUnknownKeys = true }
        fun decode(s: String) = j.decodeFromString(VueAgenda.serializer(), s)
        fun decodeDetail(s: String) = j.decodeFromString(EvenementAgenda.serializer(), s)
    }
}
