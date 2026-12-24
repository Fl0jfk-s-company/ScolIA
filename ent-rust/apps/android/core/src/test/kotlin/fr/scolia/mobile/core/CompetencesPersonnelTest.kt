package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Compétences (socle 22, C10 avec C7) : JSON tel que le serveur le sérialise, requêtes émises, règles d'écran. */
class CompetencesPersonnelTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private fun p(id: String, element: String, statut: String = "positionne", niveau: String? = "b1", date: String = "2026-12-01", version: Int = 1, annule: Boolean = false, motif: String? = null, composante: String? = null) =
        Positionnement(id, element, "E$element", "Élément $element", composante, date, statut, niveau, null, null, motif, version, if (annule) "2026-12-02T08:00:00Z" else null)

    private val liste = """[{"id":"p1","eleve_id":"e1","element_id":"x1","element_code":"LV1","element_libelle":"Comprendre l'oral","composante":"langues",
        "date":"2026-12-01","statut":"positionne","niveau_code":"b1","niveau_libelle":"B1","echelle_code":"cecrl","motif_non_evaluable":null,
        "source":"observation","version":1,"publie":false,"annule_le":null,"element_retire":false,"champ_futur":3},
        {"id":"p2","eleve_id":"e1","element_id":"x2","element_code":"LV2","element_libelle":"S'exprimer","date":"2026-12-02","statut":"non_evaluable",
        "motif_non_evaluable":"allophone_premiere_annee","source":"observation","version":2,"publie":false,"element_retire":false}]"""

    @Test
    fun les_positionnements_decodent_l_echelle_et_le_motif() = runTest {
        val s = FauxServeur(mapOf("GET /competences/eleves/e1/positionnements" to ReponseHttp(200, liste)))
        val l = client(s).competencesPositionnements("e1")
        assertEquals("cecrl", l[0].echelleCode)
        assertEquals("B1", l[0].niveauLibelle)
        assertEquals("allophone_premiere_annee", l[1].motifNonEvaluable)
        assertNull(l[1].niveauCode)
    }

    @Test
    fun l_echelle_propre_d_un_element_se_lit_et_peut_etre_absente() = runTest {
        val s = FauxServeur(
            mapOf(
                "GET /competences/elements/x1/echelle" to ReponseHttp(200, """{"element_id":"x1","echelle":"cecrl"}"""),
                "GET /competences/elements/x2/echelle" to ReponseHttp(200, """{"element_id":"x2","echelle":null}"""),
            ),
        )
        val c = client(s)
        assertEquals("cecrl", c.competencesEchelleElement("x1").echelle)
        assertNull(c.competencesEchelleElement("x2").echelle)
    }

    @Test
    fun positionner_envoie_le_motif_d_un_non_evaluable_avec_une_cle_d_idempotence() = runTest {
        val s = FauxServeur(mapOf("POST /competences/positionnements" to ReponseHttp(201, """{"id":"p9","element_id":"x2","element_code":"LV2","element_libelle":"S'exprimer","date":"2026-12-12","statut":"non_evaluable","motif_non_evaluable":"adaptation_dispositif","version":1}""")))
        val saisie = CompetencesPersonnel.verifier("e1", "x2", "non_evaluable", null, "adaptation_dispositif", "2026-12-12")
        val corps = assertNotNull(saisie.corps)
        client(s).positionner(corps, cle = "k1")
        val r = s.recues.single()
        assertTrue(r.corps!!.contains("\"motif\":\"adaptation_dispositif\""))
        assertTrue(r.corps!!.contains("\"statut\":\"non_evaluable\""))
        assertFalse(r.corps!!.contains("\"niveau\""), "pas de niveau pour un non évaluable")
        assertEquals("k1", r.entetes["Idempotency-Key"])
    }

    @Test
    fun un_non_evaluable_a_toujours_un_motif_et_les_autres_statuts_n_en_ont_pas() {
        assertNotNull(CompetencesPersonnel.verifier("e", "x", "non_evaluable", null, null, "2026-12-12").erreurs["motif"])
        assertNotNull(CompetencesPersonnel.verifier("e", "x", "non_evaluable", null, "inconnu", "2026-12-12").erreurs["motif"])
        assertNotNull(CompetencesPersonnel.verifier("e", "x", "positionne", "b1", "autre", "2026-12-12").erreurs["motif"])
        assertNotNull(CompetencesPersonnel.verifier("e", "x", "non_evalue", null, "autre", "2026-12-12").erreurs["motif"])
        assertTrue(CompetencesPersonnel.verifier("e", "x", "non_evaluable", null, "autre", "2026-12-12").erreurs.isEmpty())
    }

    @Test
    fun la_saisie_controle_element_statut_niveau_et_date() {
        assertNotNull(CompetencesPersonnel.verifier("e", null, "positionne", "b1", null, "2026-12-12").erreurs["element"])
        assertNotNull(CompetencesPersonnel.verifier("e", "x", "positionne", "", null, "2026-12-12").erreurs["niveau"])
        assertNotNull(CompetencesPersonnel.verifier("e", "x", "non_evalue", "b1", null, "2026-12-12").erreurs["niveau"])
        assertNotNull(CompetencesPersonnel.verifier("e", "x", "absent", null, null, "2026-12-12").erreurs["statut"], "absent et dispensé ne se saisissent pas")
        assertNotNull(CompetencesPersonnel.verifier("e", "x", "dispense", null, null, "2026-12-12").erreurs["statut"])
        assertNotNull(CompetencesPersonnel.verifier("e", "x", "non_evalue", null, null, "2026-12-12", date = "2026-12-13").erreurs["date"])
        assertNotNull(CompetencesPersonnel.verifier("e", "x", "non_evalue", null, null, "2026-12-12", date = "hier").erreurs["date"])
        val ok = CompetencesPersonnel.verifier("e", "x", "positionne", "b1", null, "2026-12-12", date = "2026-12-10")
        assertEquals("2026-12-10", ok.corps?.date)
        assertEquals("b1", ok.corps?.niveau)
    }

    @Test
    fun l_echelle_imposee_par_l_element_prime_sur_celle_de_l_annee() {
        val cecrl = EchelleCompetence("cecrl", "CECRL", listOf(NiveauEchelle(3, "a2", "A2"), NiveauEchelle(2, "a1", "A1")))
        val echelles = listOf(EchelleCompetence("maitrise", "Maîtrise"), cecrl)
        assertEquals("cecrl", CompetencesPersonnel.echelleImposee(echelles, "cecrl")?.code)
        assertNull(CompetencesPersonnel.echelleImposee(echelles, null))
        assertNull(CompetencesPersonnel.echelleImposee(echelles, "lsl"))
        assertEquals(listOf("a1", "a2"), CompetencesPersonnel.niveauxTries(cecrl).map { it.code })
        assertTrue(CompetencesPersonnel.aideEchelle(cecrl).contains("impose"))
        assertEquals("CECRL (langues vivantes)", CompetencesPersonnel.libelleEchelle("cecrl"))
        assertEquals("Échelle de l'année", CompetencesPersonnel.libelleEchelle(null))
    }

    @Test
    fun seuls_les_elements_publies_non_retires_et_non_blocs_se_positionnent() {
        fun el(id: String, nature: String, ordre: Int, retire: Boolean = false) = ElementCompetence(id, nature, "C$id", "L$id", if (retire) "2026-11-01T00:00:00Z" else null, ordre)
        val elements = listOf(el("3", "item", 2), el("1", "bloc", 0), el("2", "competence", 1), el("4", "item", 3, retire = true))
        val publiee = VersionDetail(VersionReferentiel("v", 1, "publiee"), elements)
        assertEquals(listOf("2", "3"), CompetencesPersonnel.elementsPositionnables(publiee).map { it.id })
        assertTrue(CompetencesPersonnel.elementsPositionnables(VersionDetail(VersionReferentiel("v", 2, "brouillon"), elements)).isEmpty())
        val r = ReferentielCompetence("r", "R", "Ref", listOf(VersionReferentiel("a", 1, "retiree"), VersionReferentiel("b", 2, "publiee")))
        assertEquals("b", CompetencesPersonnel.versionEnVigueur(r)?.id)
    }

    @Test
    fun le_motif_interne_est_lu_du_personnel() {
        val ne = p("1", "1", "non_evaluable", null, motif = "allophone_premiere_annee")
        val personnel = CompetencesPersonnel.phrasePersonnel(ne) { it }
        assertTrue(personnel.contains("motif interne : élève allophone"))
    }

    @Test
    fun le_personnel_voit_tout_les_annules_en_dernier() {
        val l = CompetencesPersonnel.classer(listOf(p("1", "1", annule = true, date = "2026-12-09"), p("2", "2", date = "2026-12-01"), p("3", "3", date = "2026-12-05")))
        assertEquals(listOf("3", "2", "1"), l.map { it.id })
    }

    @Test
    fun aucun_chemin_du_lot_ne_passe_par_le_cache_hors_ligne() {
        assertTrue("/competences/eleves/e1/positionnements".startsWith(CompetencesPersonnel.PREFIXE_CHEMINS))
    }

    @Test
    fun le_module_est_propose_seulement_a_qui_evalue() {
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_POSITIONNER_COMPETENCES))
        assertFalse(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_POSITIONNER_COMPETENCES))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(MODULE_POSITIONNER_COMPETENCES))
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("competences.evaluer", "mes_classes"))).contient(MODULE_POSITIONNER_COMPETENCES))
    }

    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)
}
