package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.Json
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Vie scolaire de l'enfant, côté famille (socle 20, lecture seule). */
class DisciplineFamilleTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val punitions = """[
      {"id":"u1","numero":"P-1","type_libelle":"Travail supplémentaire","nature":"travail","motif":"Devoir non rendu","travail":"Refaire l'exercice 4","echeance":"2026-12-18","donnee_le":"2026-12-10T10:00:00Z","etat":"donnee","etat_libelle":"À faire","retenue_debut":null,"retenue_fin":null,"retenue_lieu":null,"reponse":null,"motivation":null,"repondue_le":null,"procedure_id":null},
      {"id":"u2","numero":"P-2","type_libelle":"Retenue","nature":"retenue","motif":"Retards répétés","donnee_le":"2026-12-12T09:00:00Z","etat_libelle":"Programmée","retenue_debut":"2026-12-16T15:30:00Z","retenue_fin":"2026-12-16T16:30:00Z","retenue_lieu":"Salle 12"}]"""

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_DISCIPLINE_FAMILLE))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_DISCIPLINE_FAMILLE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "mes_classes"))).contient(MODULE_DISCIPLINE_FAMILLE))
        assertEquals(listOf(MODULE_NOTIFICATIONS, ConsultationsDossier.MODULE, SignalementHarcelement.MODULE, Demarches.MODULE, Module.PROFIL), Capacites.espacePour(me("parent"), emptyList()).modules.takeLast(5))
    }

    @Test
    fun rubrique_ouverte_fermee_ou_inconnue() {
        val e = Chemins.listeEnfants.let { Json.decodeFromString(it, """[{"id":"e1","nom":"N","prenom":"P","rubriques":["notes"]},{"id":"e2","nom":"N","prenom":"Q"}]""") }
        assertTrue(e[0].ouvre("notes"))
        assertFalse(e[0].ouvre("cahier"))
        assertTrue(e[1].ouvre("cahier"))
    }

    @Test
    fun garde_peut_voir_vs() {
        assertFalse(DisciplineFamille.peutLire(EnfantFamille("e1", "N", "P")))
        assertTrue(DisciplineFamille.peutLire(EnfantFamille("e1", "N", "P", peutVoirVs = true)))
    }

    @Test
    fun punitions_triees_et_detaillees() = runTest {
        val s = FauxServeur(mapOf("GET /eleves/e1/discipline/punitions-famille" to ReponseHttp(200, punitions)))
        val l = DisciplineFamille.ordonnerPunitions(client(s).punitionsFamille("e1"))
        assertEquals(listOf("u2", "u1"), l.map { it.id })
        assertEquals("Donnée le 12/12/2026 · Programmée", DisciplineFamille.detailPunition(l[0]))
        assertEquals(listOf("Retards répétés", "Retenue le 16/12/2026 à 16:30 à 17:30, Salle 12"), DisciplineFamille.complementsPunition(l[0]))
        assertEquals(listOf("Devoir non rendu", "Travail à rendre : Refaire l'exercice 4 pour le 18/12/2026"), DisciplineFamille.complementsPunition(l[1]))
    }

    @Test
    fun procedures_et_sanction() = runTest {
        val s = FauxServeur(mapOf("GET /eleves/e1/discipline/procedures-famille" to ReponseHttp(200, """[
          {"id":"d1","numero":"D-7","etat":"Décision rendue","qualite":"Représentant légal","faits_reproches":"Violence verbale","fin_delai_defense":"2026-12-05","decision_possible_le":null,"peut_deposer":false,"pieces":[],"mes_observations":[],
           "sanction":{"categorie":"exclusion","libelle":"Exclusion temporaire","duree_jours":2,"debut":"2026-12-14","fin":"2026-12-15","sursis":"non","decision_le":"2026-12-10","recours_jusqu_au":"2026-12-24","efface_prevu_le":null}}]"""
        )))
        val p = client(s).proceduresFamille("e1").single()
        assertEquals("Procédure D-7 · Décision rendue · Représentant légal", DisciplineFamille.detailProcedure(p))
        assertEquals("Représentant légal", DisciplineFamille.libelleQualite("representant_legal"))
        assertEquals("autre", DisciplineFamille.libelleQualite("autre"))
        assertEquals(
            listOf(
                "Faits reprochés : Violence verbale", "Observations possibles jusqu'au 05/12/2026",
                "Sanction : Exclusion temporaire (2 jours)", "Du 14/12/2026 au 15/12/2026", "Recours possible jusqu'au 24/12/2026",
            ),
            DisciplineFamille.complementsProcedure(p),
        )
    }

    @Test
    fun suivis_en_cours_d_abord() = runTest {
        val s = FauxServeur(mapOf("GET /discipline/famille/eleves/e1/suivis" to ReponseHttp(200, """[
          {"numero":"S-1","motif":"comportement","ouvert_le":"2026-09-10T08:00:00Z","en_cours":false,"referent_nom":null,"entrees":[]},
          {"numero":"S-2","motif":"decrochage_scolaire","ouvert_le":"2026-11-02T08:00:00Z","en_cours":true,"referent_nom":"Mme Roux",
           "entrees":[{"nature":"point_d_etape","tenue_le":"2026-12-01","texte":"Progrès notables","signe_eleve_le":"2026-12-01","signe_representant_le":null}]}]""")))
        val l = DisciplineFamille.ordonnerSuivis(client(s).suivisFamille("e1"))
        assertEquals(listOf("S-2", "S-1"), l.map { it.numero })
        assertEquals("Ouvert le 02/11/2026 · En cours · Référent : Mme Roux", DisciplineFamille.detailSuivi(l[0]))
        assertEquals("Terminé", DisciplineFamille.detailSuivi(l[1]).substringAfterLast(" · "))
        assertEquals("01/12/2026 · Point d etape : Progrès notables", DisciplineFamille.ligneEntree(l[0].entrees[0]))
        assertEquals("Decrochage scolaire", DisciplineFamille.lisible("decrochage_scolaire"))
    }

    @Test
    fun contester_une_punition() = runTest {
        val s = FauxServeur(mapOf("POST /discipline/punitions/u1/contester" to ReponseHttp(201, """{"id":"c1","punition_id":"u1","echeance":"2027-01-12"}""")))
        assertNull(DisciplineFamille.contestation("   "))
        assertNull(DisciplineFamille.contestation("a".repeat(DisciplineFamille.MAX_CONTESTATION + 1)))
        val c = client(s).contesterPunition("u1", DisciplineFamille.contestation(" Erreur sur la date ")!!, "k1")
        assertEquals("Contestation envoyée. Réponse attendue avant le 12/01/2027.", DisciplineFamille.infoContestation(c))
    }

    @Test
    fun ma_discipline_pour_l_eleve_seul() {
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_MA_DISCIPLINE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_MA_DISCIPLINE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_MA_DISCIPLINE))
    }
}
