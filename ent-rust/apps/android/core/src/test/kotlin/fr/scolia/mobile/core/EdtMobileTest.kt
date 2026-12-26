package fr.scolia.mobile.core

import kotlinx.serialization.json.Json
import java.time.LocalDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

class EdtMobileTest {
    private val json = Json { ignoreUnknownKeys = true }

    private fun seance(statut: String, remplacant: String? = null) = SeanceSemaine(
        "c1", "2027-03-08", classe = "4B", matiereLibelle = "Maths", profNom = "M. A", remplacantUserId = remplacant,
        remplacantNom = remplacant?.let { "Mme B" }, salle = "12", heureDebut = "08:00:00", heureFin = "09:00:00", statut = statut,
    )

    @Test
    fun semaine_lue_et_jours_fermes_inclus() {
        val s = json.decodeFromString(
            SemaineEdt.serializer(),
            """{"lundi":"2027-03-08","semaine_ab":"A","jours_fermes":[{"jour":"2027-03-10","libelle":"Férié"}],
               "seances":[{"creneau_id":"c1","jour":"2027-03-08","classe":"4B","classe_id":"k","groupe_id":null,
               "matiere_libelle":"Maths","prof_user_id":"u","prof_nom":null,"remplacant_user_id":null,"remplacant_nom":null,
               "salle":null,"heure_debut":"08:00:00","heure_fin":"09:00:00","statut":"annulee","deplace_vers":null,"deplace_depuis":null}]}""",
        )
        assertEquals(listOf("2027-03-08", "2027-03-10"), EdtMobile.jours(s))
        assertTrue(EdtMobile.sansCours(s.seances.single()))
        assertEquals("Annulé", EdtMobile.changement(s.seances.single(), "u"))
    }

    @Test
    fun changements_visibles() {
        assertNull(EdtMobile.changement(seance("prevue"), "u"))
        assertEquals("Remplacé par Mme B", EdtMobile.changement(seance("remplacee", "r"), "u"))
        assertEquals("Vous remplacez M. A", EdtMobile.changement(seance("remplacee", "u"), "u"))
        val salle = ChangementEdt("c1", "2027-03-08", "changement_salle", nouvelleSalle = "12")
        assertEquals("Salle changée : 12", EdtMobile.changement(seance("prevue"), "u", listOf(salle)))
    }

    @Test
    fun chemins_et_lundi() {
        assertEquals("/edt/semaine?jour=2027-03-08", EdtMobile.cheminSemaine("2027-03-08"))
        assertEquals("/edt/semaine?cible=eleve&id=e1&jour=2027-03-08", EdtMobile.cheminSemaine("2027-03-08", "e1"))
        assertEquals(LocalDate.parse("2027-03-15"), EdtMobile.lundi(LocalDate.parse("2027-03-14"), 1))
    }

    @Test
    fun demain_lu() {
        val t = json.decodeFromString(
            TableauDemain.serializer(),
            """{"jour":"2027-03-09","intervenants_absents":[{"user_id":"u","nb_seances":3,"nb_sans_decision":2}],
               "seances_non_assurees":[{"seance_id":"s","jour":"2027-03-09","heure_debut":"08:00:00","heure_fin":"09:00:00","cours_id":null,"classe":"4B","raison":"cours_vacant"}],
               "remplacements_faits":1,"remplacements_a_faire":2,"salles_fermees":[],
               "changements":{"annulees":2,"deplacees":0,"neutralisees":0,"modifiees":1,"ajoutees":0},
               "permanences":[{"heure_debut":"08:00:00","heure_fin":"09:00:00","effectif":24}],"notifications":{"envoyees":0,"a_envoyer":0}}""",
        )
        assertEquals("2 annulée(s), 1 modifiée(s)", EdtMobile.resumeChangements(t.changements))
        assertEquals("Poste vacant", EdtMobile.raisonNonAssuree(t.seancesNonAssurees.single().raison))
        assertEquals(24, t.permanences.single().effectif)
    }

    @Test
    fun demandes_gestes_permis() {
        val d = EdtDemande("d", "echange", "a", collegueUserId = "b", etat = "en_attente_collegue")
        assertTrue(EdtMobile.aRepondre(d, "b"))
        assertFalse(EdtMobile.aRepondre(d, "a"))
        assertTrue(EdtMobile.annulable(d, "a"))
        val attente = d.copy(etat = "en_attente_adjoint")
        assertTrue(EdtMobile.decidable(attente, "z"))
        assertFalse(EdtMobile.decidable(attente, "a"))
        assertFalse(EdtMobile.decisionValide(false, " "))
        assertTrue(EdtMobile.decisionValide(true, ""))
        val bloque = ResultatDemandeEdt(attente, false, listOf(ConflitDemande("salle_occupee")))
        assertTrue("salle_occupee" in EdtMobile.messageDecision(bloque))
    }

    @Test
    fun modules_selon_les_droits() {
        fun c(vararg actions: String) = ContexteModule(Profil.PERSONNEL, actions.map { Droit(it, "etablissement") }, false, emptySet())
        assertTrue(EdtMobile.DECLARATION_DEMAIN.visiblePour(c("edt.demain_lire")))
        assertFalse(EdtMobile.DECLARATION_DEMAIN.visiblePour(c("edt.demande_faire")))
        assertTrue(EdtMobile.DECLARATION_DEMANDES.visiblePour(c("edt.demande_traiter")))
        assertFalse(EdtMobile.DECLARATION_DEMANDES.visiblePour(c()))
    }
}
