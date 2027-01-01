package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Examens, côté famille (socle 38, lecture seule). */
class ExamensTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val convocations = """[
      {"candidat_id":"k2","eleve_id":"e1","epreuve_id":"p2","libelle":"Mathématiques","debut":"2026-06-19T07:30:00Z","duree_minutes":90,"salle":"B12","numero_table":4,"materiel":"Calculatrice","modifiee":true,"mesures":["Tiers-temps"]},
      {"candidat_id":"k1","eleve_id":"e1","epreuve_id":"p1","libelle":"Français","debut":"2026-06-18T07:30:00.123456Z","duree_minutes":180,"salle":"","numero_table":0,"materiel":null,"modifiee":false,"mesures":[]},
      {"candidat_id":"k3","eleve_id":"e2","epreuve_id":"p3","libelle":"Histoire","debut":"2026-06-18T12:00:00Z","duree_minutes":45,"salle":"A1","numero_table":1,"modifiee":false,"mesures":[]}]"""

    @Test
    fun module_pour_la_famille_et_l_eleve() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_EXAMENS))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_EXAMENS))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "mes_classes"))).contient(MODULE_EXAMENS))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("parent"), emptyList()).modules.last())
    }

    @Test
    fun inscriptions_de_l_enfant_et_ce_qu_il_reste_a_faire() = runTest {
        val s = FauxServeur(mapOf("GET /examens/mes-inscriptions" to ReponseHttp(200, """[
          {"inscription_id":"i1","eleve_id":"e1","examen":"dnb","serie":null,"etat":"confirmee","options":[],"a_signer":"c1","deja_signee_par_moi":false,"signee":false,"peut_signer":true},
          {"inscription_id":"i2","eleve_id":"e2","examen":"cap","serie":"X","etat":"preparee","options":["lv1:anglais"],"a_signer":null,"deja_signee_par_moi":false,"signee":false,"peut_signer":false}]""")))
        val l = Examens.inscriptionsDe("e1", client(s).mesInscriptionsExamens())
        assertEquals(listOf("i1"), l.map { it.inscriptionId })
        assertEquals("À signer sur le web", Examens.etatInscription(l.first()))
    }

    @Test
    fun convocations_filtrees_par_enfant_et_triees() = runTest {
        val s = FauxServeur(mapOf("GET /examens/mes-convocations" to ReponseHttp(200, convocations)))
        val l = client(s).mesConvocationsExamens()
        assertEquals(3, l.size)
        val e1 = Examens.convocationsDe("e1", l)
        assertEquals(listOf("Français", "Mathématiques"), e1.map { it.libelle })
        assertEquals(listOf("Histoire"), Examens.convocationsDe("e2", l).map { it.libelle })
        assertTrue(Examens.convocationsDe("inconnu", l).isEmpty())
    }

    @Test
    fun calendrier_de_l_enfant() = runTest {
        val s = FauxServeur(mapOf("GET /examens/mes-epreuves" to ReponseHttp(200, """[
          {"epreuve_id":"p1","session":"Brevet blanc","libelle":"Français","debut":"2026-06-18T07:30:00Z","duree_minutes":180,"materiel":null,"eleve_id":"e1","eleve":"Léa"},
          {"epreuve_id":"p1","session":"Brevet blanc","libelle":"Français","debut":"2026-06-18T07:30:00Z","duree_minutes":180,"eleve_id":"e2","eleve":"Tom"}]""")))
        val l = Examens.calendrierDe("e1", client(s).mesEpreuvesExamens())
        assertEquals("18/06/2026 à 09:30 · 3 h · Brevet blanc", Examens.detailEpreuve(l.single()))
    }

    @Test
    fun heures_de_paris_et_durees() {
        // Juin : Paris est en UTC+2.
        assertEquals("19/06/2026 à 09:30", Examens.dateHeure("2026-06-19T07:30:00Z"))
        assertEquals("18/06/2026 à 09:30", Examens.dateHeure("2026-06-18T07:30:00.123456Z"))
        // Décembre : UTC+1.
        assertEquals("15/12/2026 à 10:00", Examens.dateHeure("2026-12-15T09:00:00Z"))
        assertEquals("illisible", Examens.dateHeure("illisible"))
        assertEquals("45 min", Examens.duree(45))
        assertEquals("2 h", Examens.duree(120))
        assertEquals("1 h 30", Examens.duree(90))
    }

    @Test
    fun details_de_convocation() = runTest {
        val s = FauxServeur(mapOf("GET /examens/mes-convocations" to ReponseHttp(200, convocations)))
        val e1 = Examens.convocationsDe("e1", client(s).mesConvocationsExamens())
        assertEquals("18/06/2026 à 09:30 · 3 h · Salle à venir", Examens.detailConvocation(e1[0]))
        assertEquals("19/06/2026 à 09:30 · 1 h 30 · Salle B12, table 4", Examens.detailConvocation(e1[1]))
        assertEquals(emptyList(), Examens.complementsConvocation(e1[0]))
        assertEquals(
            listOf("Modifiée depuis la première publication", "Matériel : Calculatrice", "Aménagements prévus : Tiers-temps"),
            Examens.complementsConvocation(e1[1]),
        )
    }

    @Test
    fun certifications_et_invitations() = runTest {
        val s = FauxServeur(mapOf(
            "GET /examens/eleves/e1/certifications" to ReponseHttp(200, """[
              {"passage_id":"a","eleve_id":"e1","certification":"Pix","passe_le":"2026-05-02","resultat":"echoue","niveau":null,"attestation_id":null,"attestation_le":null},
              {"passage_id":"b","eleve_id":"e1","certification":"PSC1","passe_le":"2026-05-20","resultat":"reussi","niveau":"Complet","attestation_id":"x","attestation_le":"2026-05-21T08:00:00Z"}]"""),
            "GET /examens/eleves/e1/invitations" to ReponseHttp(200, """[
              {"ceremonie_id":"c1","titre":"Remise 2025","lieu":null,"a_lieu_le":"2025-07-03T16:30:00Z","etat":"tenue","presence":"confirmee","accord_responsable":true,"opposition":false,"majeur":false},
              {"ceremonie_id":"c2","titre":"Remise des diplômes","lieu":"Gymnase","a_lieu_le":"2026-07-03T16:30:00Z","etat":"convoquee","presence":"attendue","accord_responsable":false,"opposition":true,"majeur":false}]"""),
        ))
        val p = Examens.ordonnerPassages(client(s).certificationsEleve("e1"))
        assertEquals(listOf("PSC1", "Pix"), p.map { it.certification })
        assertEquals("Passé le 20/05/2026 · niveau Complet · attestation disponible", Examens.detailPassage(p[0]))
        assertEquals("Passé le 02/05/2026", Examens.detailPassage(p[1]))
        assertEquals("Réussi", Examens.libelleResultat("reussi"))
        assertEquals("Non réussi", Examens.libelleResultat("echoue"))

        val i = Examens.ordonnerInvitations(client(s).invitationsEleve("e1"))
        assertEquals(listOf("c2", "c1"), i.map { it.ceremonieId }, "la cérémonie à venir passe avant la cérémonie tenue")
        assertEquals("03/07/2026 à 18:30 · Gymnase · Convocations envoyées", Examens.detailInvitation(i[0]))
        assertEquals(
            listOf("Réponse attendue", "Accord de publication non donné", "Opposition au droit à l'image déposée"),
            Examens.decisionsInvitation(i[0]),
        )
        assertEquals(
            listOf("Aucune opposition déposée"),
            Examens.decisionsInvitation(i[1].copy(majeur = true, presence = "attendue")).drop(1),
        )
    }

    @Test
    fun passages_oraux_tries_et_libelles() = runTest {
        val s = FauxServeur(mapOf("GET /examens/oral/mes-passages" to ReponseHttp(200, """[
          {"epreuve_id":"p1","candidat_id":"k1","jury":"Jury 2","debut":"2026-06-22T08:30:00Z","fin":"2026-06-22T08:50:00Z","salle_epreuve_id":null,"etat":"planifie"},
          {"epreuve_id":"p1","candidat_id":"k1","jury":"Jury 1","debut":"2026-06-21T08:00:00Z","fin":"2026-06-21T08:20:00Z","salle_epreuve_id":"s1","etat":"passe"}]""")))
        val l = Examens.ordonnerPassagesOraux(client(s).mesPassagesOraux())
        assertEquals(listOf("Jury 1", "Jury 2"), l.map { it.jury })
        assertEquals("21/06/2026 à 10:00 – 10:20 · Jury 1", Examens.detailPassageOral(l[0]))
        assertEquals("Passé", Examens.libelleEtatPassageOral("passe"))
        assertEquals("Planifié", Examens.libelleEtatPassageOral("planifie"))
        assertEquals("Absent", Examens.libelleEtatPassageOral("absent"))
    }

    @Test
    fun resultats_publies_filtres_par_enfant() = runTest {
        val s = FauxServeur(mapOf("GET /examens/mes-resultats" to ReponseHttp(200, """[
          {"eleve_id":"e1","examen_code":"DNB","session_libelle":"2025","decision":"ajourne","mention":null,"moyenne":null,"date_resultat":"2025-07-05"},
          {"eleve_id":"e1","examen_code":"BAC","session_libelle":"2026","decision":"admis","mention":"tres_bien","moyenne":15.5,"date_resultat":"2026-07-04"},
          {"eleve_id":"e2","examen_code":"DNB","session_libelle":"2026","decision":"second_groupe","date_resultat":"2026-07-04"}]""")))
        val l = client(s).mesResultatsExamens()
        val e1 = Examens.resultatsDe("e1", l)
        assertEquals(listOf("BAC", "DNB"), e1.map { it.examenCode }, "le plus récent d'abord")
        assertEquals("BAC · 2026", Examens.titreResultat(e1[0]))
        assertEquals("Résultat du 04/07/2026 · Mention très bien · moyenne 15,50", Examens.detailResultat(e1[0]))
        assertEquals("Résultat du 05/07/2025", Examens.detailResultat(e1[1]), "ni mention ni moyenne : rien d'inventé")
        assertEquals("Admis", Examens.libelleDecision("admis"))
        assertEquals("Ajourné", Examens.libelleDecision("ajourne"))
        assertEquals("Second groupe", Examens.libelleDecision("second_groupe"))
        assertEquals("Admis après le second groupe", Examens.libelleDecision("admis_apres_second_groupe"))
        assertEquals(listOf("DNB"), Examens.resultatsDe("e2", l).map { it.examenCode })
        assertTrue(Examens.resultatsDe("e3", l).isEmpty())
    }

    @Test
    fun refus_du_serveur_remonte() = runTest {
        val s = FauxServeur(mapOf("GET /examens/eleves/e1/certifications" to ReponseHttp(403, "interdit")))
        runCatching { client(s).certificationsEleve("e1") }.let { assertTrue(it.exceptionOrNull() is ErreurApi.Interdit) }
    }
}
