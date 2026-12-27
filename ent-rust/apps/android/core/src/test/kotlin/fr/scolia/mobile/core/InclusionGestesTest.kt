package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Inclusion, lots IN3b (mesures en classe), IN4a (AESH), IN5a et IN5b (réunions, bilans) : requêtes, saisie, droits, contrat. */
class InclusionGestesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun ctx(profil: Profil, vararg actions: String, deja: Set<Module> = emptySet()) =
        ContexteModule(profil, actions.map { Droit(it, "etablissement") }, false, deja)

    // ---------- Droits d'affichage (le serveur reste juge) ----------

    @Test
    fun modules_visibles_selon_le_profil() {
        assertTrue(InclusionMesures.DECLARATION.visiblePour(ctx(Profil.FAMILLE)))
        assertTrue(InclusionMesures.DECLARATION.visiblePour(ctx(Profil.ELEVE)))
        assertTrue(InclusionMesures.DECLARATION.visiblePour(ctx(Profil.PERSONNEL, "amenagements.lire")))
        assertFalse(InclusionMesures.DECLARATION.visiblePour(ctx(Profil.PERSONNEL)))
        assertTrue(InclusionAesh.DECLARATION.visiblePour(ctx(Profil.PERSONNEL, "accompagnement.gerer")))
        assertFalse(InclusionAesh.DECLARATION.visiblePour(ctx(Profil.PERSONNEL, deja = setOf(Module.AESH))))
        assertFalse(InclusionAesh.DECLARATION.visiblePour(ctx(Profil.PERSONNEL)))
        assertFalse(InclusionAesh.DECLARATION.visiblePour(ctx(Profil.FAMILLE, "accompagnement.gerer")))
        assertTrue(InclusionReunions.DECLARATION.visiblePour(ctx(Profil.PERSONNEL, "amenagements.lire")))
        assertFalse(InclusionReunions.DECLARATION.visiblePour(ctx(Profil.FAMILLE)))
        assertEquals(setOf(115, 116, 117), listOf(InclusionMesures.MODULE, InclusionAesh.MODULE, InclusionReunions.MODULE).map { it.ordre }.toSet())
    }

    // ---------- Mesures ----------

    @Test
    fun application_saisie_et_corps() {
        assertEquals("Choisissez la raison.", InclusionMesures.erreurApplication(false, null))
        assertEquals("Choisissez la raison.", InclusionMesures.erreurApplication(false, "inconnu"))
        assertNull(InclusionMesures.erreurApplication(false, "temps"))
        assertNull(InclusionMesures.erreurApplication(true, null))
        // Une mesure appliquée n'envoie jamais de motif (le serveur le refuse).
        assertNull(InclusionMesures.corpsApplication("e1", "c", true, "temps").motif)
        assertEquals("impossible", InclusionMesures.corpsApplication("e1", "c", false, "temps").statut)
        assertEquals("8 sur 10 appliquées", InclusionMesures.tauxApplication(SyntheseApplication("e", "N", "P", "c", "l", 8, 2)))
        assertEquals("Aucune note", InclusionMesures.tauxApplication(SyntheseApplication("e", "N", "P", "c", "l", 0, 0)))
        assertEquals("En attente de réponse", InclusionMesures.libelleReponse(null))
    }

    @Test
    fun application_requete_json() = runTest {
        val s = FauxServeur(mapOf("POST /inclusion/mesures/application" to ReponseHttp(204, "")))
        client(s).noterApplication(InclusionMesures.corpsApplication("e1", "tiers_temps", false, "materiel"))
        val r = s.recues.single()
        assertTrue(r.corps!!.contains("\"statut\":\"impossible\""))
        assertTrue(r.corps!!.contains("\"eleve_id\":\"e1\""))
    }

    // ---------- AESH ----------

    @Test
    fun heures_et_plages() {
        assertEquals("08:30:00", InclusionAesh.heureServeur("8:30"))
        assertEquals("08:30:00", InclusionAesh.heureServeur("08h30"))
        assertEquals("10:00:00", InclusionAesh.heureServeur("10 h"))
        assertEquals("14:05:00", InclusionAesh.heureServeur("14:05:00"))
        assertNull(InclusionAesh.heureServeur("25:00"))
        assertNull(InclusionAesh.heureServeur("abc"))
        assertEquals("La fin doit être après le début.", InclusionAesh.plage(1, "10:00", "9:00").second)
        assertEquals("Choisissez le jour.", InclusionAesh.plage(0, "8:00", "9:00").second)
        val p = InclusionAesh.plage(2, "8h", "10h30").first
        assertEquals(PlageAccompagnement("cours", 2, "08:00:00", "10:30:00"), p)
    }

    @Test
    fun affectation_et_fin() {
        assertEquals("Choisissez l'accompagnant.", InclusionAesh.erreurAffectation(null, "individuelle", "720", ""))
        assertEquals("Choisissez le type d'accompagnement.", InclusionAesh.erreurAffectation("g1", null, "720", ""))
        assertNotNull(InclusionAesh.erreurAffectation("g1", "individuelle", "0", ""))
        assertEquals("Date de début invalide (AAAA-MM-JJ).", InclusionAesh.erreurAffectation("g1", "individuelle", "720", "2027-02-30"))
        assertNull(InclusionAesh.erreurAffectation("g1", "mutualisee", " 720 ", "2027-02-28"))
        val c = InclusionAesh.corpsAffectation("e1", "g1", "mutualisee", " 720 ", " ", true)
        assertEquals(720, c.minutesNotifiees)
        assertNull(c.du)
        assertEquals("Choisissez le motif de fin.", InclusionAesh.erreurFin(null))
        assertNull(InclusionAesh.erreurFin("fin_mission"))
        assertEquals("2 h planifiées sur 12 h notifiées — il manque 10 h à planifier", InclusionAesh.resume(120, 720))
        assertEquals("1 h 30", InclusionAesh.duree(90))
    }

    // ---------- Réunions ----------

    @Test
    fun reunions_saisie() {
        assertEquals("Choisissez l'élève.", InclusionReunions.erreurPlanification(null, "ess", "2027-01-12", ""))
        assertEquals("Indiquez la date (AAAA-MM-JJ).", InclusionReunions.erreurPlanification("e1", "ess", "12/01/2027", ""))
        assertEquals("Heure invalide (par exemple 14 h 30).", InclusionReunions.erreurPlanification("e1", "ess", "2027-01-12", "99"))
        assertNull(InclusionReunions.erreurPlanification("e1", "ess", "2027-01-12", "14h30"))
        val c = InclusionReunions.corpsPlanification("e1", "ess", "2027-01-12", "14h30", " Salle 12 ")
        assertEquals("14:30:00", c.heure)
        assertEquals("Salle 12", c.lieu)
        assertNull(InclusionReunions.corpsPlanification("e1", "ess", "2027-01-12", "", " ").heure)
        // Famille et élève ne se convoquent pas depuis le mobile (aucun compte à désigner) : le web.
        assertEquals("Choisissez la qualité.", InclusionReunions.erreurConvoque("famille", null, "X"))
        assertNotNull(InclusionReunions.erreurConvoque("professeur", null, ""))
        assertNotNull(InclusionReunions.erreurConvoque("professeur", "g1", "Nom"))
        assertNull(InclusionReunions.erreurConvoque("enseignant_referent", null, "M. Roux"))
        assertEquals("g1", InclusionReunions.corpsConvoque("professeur", "g1", "").agentId)
        assertEquals("M. Roux", InclusionReunions.corpsConvoque("enseignant_referent", null, " M. Roux ").nomExterne)
        assertEquals("Choisissez le motif.", InclusionReunions.erreurMotif(null))
        assertNull(InclusionReunions.erreurMotif("famille_absente"))
        assertNotNull(InclusionReunions.erreurCompteRendu("  "))
        assertNotNull(InclusionReunions.erreurCompteRendu("a".repeat(4001)))
        assertNull(InclusionReunions.erreurCompteRendu("a".repeat(4000)))
        assertNotNull(InclusionReunions.erreurBilan("", "x"))
        assertNull(InclusionReunions.erreurBilan("Français", "Bien."))
    }

    @Test
    fun reunions_tri_et_etats() {
        fun r(id: String, jour: String, statut: String, diffuse: String? = null) =
            ReunionVue(id, "e", "N", "P", "ess", jour, null, null, statut, null, 0, diffuse)
        val l = InclusionReunions.trier(listOf(r("1", "2026-10-01", "tenue"), r("2", "2027-02-01", "planifiee"), r("3", "2027-01-01", "planifiee"), r("4", "2026-11-01", "annulee")))
        assertEquals(listOf("3", "2", "4", "1"), l.map { it.id })
        assertTrue(InclusionReunions.modifiable(l[0]))
        assertTrue(InclusionReunions.diffusable(r("5", "2026-10-01", "tenue")))
        assertFalse(InclusionReunions.diffusable(r("6", "2026-10-01", "tenue", "2026-10-02T10:00:00Z")))
        assertFalse(InclusionReunions.diffusable(r("7", "2026-10-01", "planifiee")))
    }

    @Test
    fun reunions_requetes() = runTest {
        val s = FauxServeur(mapOf(
            "POST /inclusion/reunions/r%2F1/tenue" to ReponseHttp(200, """{"id":"r/1","eleve_id":"e","nom":"N","prenom":"P","nature":"ess","jour":"2027-01-12","statut":"tenue"}"""),
            "DELETE /inclusion/reunions/r1/convoques/p1" to ReponseHttp(204, ""),
            "POST /inclusion/reunions/r1/diffusion" to ReponseHttp(204, ""),
        ))
        val c = client(s)
        val v = c.tenirReunion("r/1", InclusionReunions.corpsTenue(mapOf("p2" to true, "p1" to false), listOf("orientation")))
        assertEquals("tenue", v.statut)
        assertEquals("""{"presences":[{"participant_id":"p1","present":false},{"participant_id":"p2","present":true}],"decisions":[{"decision":"orientation"}]}""", s.recues[0].corps)
        c.deconvoquer("r1", "p1")
        c.diffuserReleve("r1")
        assertEquals(listOf("POST", "DELETE", "POST"), s.recues.map { it.methode })
    }

    // ---------- Contrat (fixtures partagées avec iOS) ----------

    @Test
    fun contrat_mesures() = runTest {
        ContratModule.verifier(
            "inclusion_mesures",
            mapOf(
                "non_lues" to { c -> c.mesuresNonLues() },
                "application" to { c -> c.noterApplication(InclusionMesures.corpsApplication("e1", "temps_supplementaire", true, null)) },
                "synthese" to { c -> c.syntheseApplication() },
                "signalements" to { c -> c.signalementsMesures() },
                "signaler" to { c -> c.signalerNonApplication(SignalerNonApplicationBody("e1", "temps_supplementaire")) },
                "repondre" to { c -> c.traiterSignalement("s1", TraiterSignalementBody("corrigee")) },
                "mes_signalements" to { c -> c.mesSignalementsMesures() },
                "lecture" to { c -> c.lireMesures("e1") },
            ),
        )
    }

    @Test
    fun contrat_aesh() = runTest {
        val plages = DefinirPlagesBody(listOf(PlageAccompagnement("cours", 1, "08:00:00", "10:00:00")))
        ContratModule.verifier(
            "inclusion_aesh",
            mapOf(
                "accompagnements" to { c -> c.accompagnements("e1") },
                "affecter" to { c -> c.affecterAccompagnant(InclusionAesh.corpsAffectation("e1", "g1", "individuelle", "720", "", false)) },
                "plages" to { c -> c.definirPlages("a1", plages) },
                "fin" to { c -> c.terminerAccompagnement("a1", TerminerAccompagnementBody("fin_mission")) },
                "synthese" to { c -> c.syntheseAccompagnements() },
                "mes_accompagnes" to { c -> c.mesAccompagnes() },
                "notes" to { c -> c.notesAccompagnement("a1") },
                "noter" to { c -> c.noterAccompagnement("a1", Inclusion.corpsNote("Séance calme.")) },
            ),
        )
    }

    @Test
    fun contrat_reunions() = runTest {
        ContratModule.verifier(
            "inclusion_reunions",
            mapOf(
                "reunions" to { c -> c.reunionsEleve("e1") },
                "planifier" to { c -> c.planifierReunion(InclusionReunions.corpsPlanification("e1", "ess", "2027-01-12", "14h30", "Salle 12")) },
                "report" to { c -> c.reporterReunion("r1", InclusionReunions.corpsReport("2027-01-19", "")) },
                "annulation" to { c -> c.annulerReunion("r1", AnnulerReunionBody("sans_objet")) },
                "convoquer" to { c -> c.convoquer("r1", InclusionReunions.corpsConvoque("professeur", "g1", "")) },
                "deconvoquer" to { c -> c.deconvoquer("r1", "p1") },
                "tenue" to { c -> c.tenirReunion("r1", InclusionReunions.corpsTenue(mapOf("p1" to true), listOf("orientation"))) },
                "comptes_rendus" to { c -> c.comptesRendus("r1") },
                "compte_rendu" to { c -> c.ajouterCompteRendu("r1", NouveauCompteRenduBody("Point sur les aménagements.")) },
                "diffusion" to { c -> c.diffuserReleve("r1") },
                "bilans" to { c -> c.bilansReunion("r1") },
                "bilans_demande" to { c -> c.demanderBilans("r1", DemanderBilansBody("2027-01-10")) },
                "bilan" to { c -> c.saisirBilan("r1", NouveauBilanBody("Français", "Participe volontiers à l'oral.")) },
                "mes_bilans" to { c -> c.mesBilansARediger() },
                "mes_convocations" to { c -> c.mesConvocations() },
            ),
        )
    }
}
