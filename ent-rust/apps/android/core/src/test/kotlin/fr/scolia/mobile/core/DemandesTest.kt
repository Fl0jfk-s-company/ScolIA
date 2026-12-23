package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Socle N1 (demandes) et ST1 (périodes de stage) sur mobile. */
class DemandesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)
    private fun d(statut: String, objet: String? = "Objet") = DemandeGuichet("1", "DEM-1", "n", statut, objet = objet, deposeLe = "2027-03-08T09:30:00Z", version = 2)
    private fun f(statut: String = "deposee", urgence: String = "normale", prise: Boolean = false, conf: String = "C0") =
        DemandeFile("1", "DEM-1", "n", statut, conf, urgence, "Objet", "2027-03-08T09:30:00Z", prise, 1)
    private fun nature(formulaire: String? = null, eleve: Boolean = false, champs: Boolean = false) = NatureGuichet("n", "Attestation", formulaire = formulaire, eleveRequis = eleve, champsObligatoires = champs, delaiTraitementJours = 2, messageAccueil = "Sous deux jours.")

    @Test
    fun modules_selon_les_droits() {
        val deposer = Capacites.espacePour(me("prof"), listOf(Droit("demandes.deposer", "etablissement")))
        assertTrue(deposer.contient(Demandes.MODULE))
        assertFalse(deposer.contient(DemandesAValider.MODULE))
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("demandes.hse.decider", "etablissement"))).contient(DemandesAValider.MODULE))
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("demandes.repro.valider", "etablissement"))).contient(DemandesAValider.MODULE))
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("stages.lire", "etablissement"))).contient(PeriodesStage.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("stages.lire", "mes_classes"))).contient(PeriodesStage.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), listOf(Droit("demandes.deposer", "etablissement"))).contient(Demandes.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(PeriodesStage.MODULE))
    }

    @Test
    fun mes_demandes_ordre_et_gestes() {
        val l = Demandes.ordonner(listOf(d("close"), d("deposee"), d("en_attente_demandeur")))
        assertEquals(listOf("en_attente_demandeur", "deposee", "close"), l.map { it.statut })
        assertEquals("DEM-1 · Objet", Demandes.titre(d("prise")))
        assertEquals("DEM-1 · Sans objet", Demandes.titre(d("prise", null)))
        assertEquals("Prise en charge · déposée le 08/03/2027", Demandes.detail(d("prise")))
        assertTrue(Demandes.annulable(d("deposee")))
        assertFalse(Demandes.annulable(d("en_attente_demandeur")))
        assertFalse(Demandes.annulable(d("prise")))
        assertFalse(Demandes.annulable(d("close")))
    }

    @Test
    fun depot_au_guichet() {
        val g = GuichetDemandes(listOf(nature(), nature("/web/demandes/hse"), nature(eleve = true), nature(champs = true)))
        assertEquals(1, Demandes.nomsDeposables(g).size)
        assertEquals(3, Demandes.surLeWeb(g).size)
        assertNull(Demandes.corps(nature(champs = true), "Panne", "Texte"))
        assertEquals("Sous deux jours. Délai habituel : 2 jour(s).", Demandes.descriptionNature(nature()))
        val b = assertNotNull(Demandes.corps(nature(), " Attestation ", " Pour la CAF "))
        assertEquals(DepotDemandeBody("n", "Attestation", "Pour la CAF"), b)
        assertNull(Demandes.corps(nature(), "x", " ")?.texte)
        assertNull(Demandes.corps(null, "x", ""))
        assertNull(Demandes.corps(nature(), " ", ""))
        assertNull(Demandes.corps(nature("/web/x"), "x", ""))
        assertNull(Demandes.corps(nature(eleve = true), "x", ""))
        assertNull(Demandes.corps(nature(), "o".repeat(201), ""))
    }

    @Test
    fun ma_file_priorites_et_prise() {
        val l = Demandes.ordonnerFile(listOf(f(prise = true), f(), f(urgence = "haute"), f(urgence = "securite")))
        assertEquals(listOf("securite", "haute", "normale", "normale"), l.map { it.urgence })
        assertTrue(Demandes.prenable(f()))
        assertFalse(Demandes.prenable(f(prise = true)))
        assertFalse(Demandes.prenable(f(statut = "close")))
        assertEquals("Déposée · SÉCURITÉ · confidentiel · à prendre · 08/03/2027", Demandes.detailFile(f(urgence = "securite", conf = "C2")))
    }

    @Test
    fun hse_durees_et_decisions() {
        assertEquals("1 h 30", DemandesAValider.duree(6))
        assertEquals("2 h", DemandesAValider.duree(8))
        assertEquals("45 min", DemandesAValider.duree(3))
        assertEquals(6, DemandesAValider.quartsDepuisHeures("1,5"))
        assertEquals(1, DemandesAValider.quartsDepuisHeures("0.25"))
        assertNull(DemandesAValider.quartsDepuisHeures("0,1"))
        assertNull(DemandesAValider.quartsDepuisHeures("0"))
        assertNull(DemandesAValider.quartsDepuisHeures("x"))
        val l = LigneHse("1", "DEM-9", "en_validation", "Remplacement", 8, null, 0, 0, null, "2027-03-31")
        assertEquals("DEM-9 · Remplacement", DemandesAValider.titreHse(l))
        assertEquals("Demandé : 2 h · jusqu'au 31/03/2027", DemandesAValider.detailHse(l))
        val e = EnveloppeHse(true, 400, 120, 60, 5)
        assertTrue(DemandesAValider.depasse(l, e))
        assertFalse(DemandesAValider.depasse(l, e.copy(restantQuarts = 280)))
        assertFalse(DemandesAValider.depasse(l, EnveloppeHse(saisie = false)))
        assertEquals("Enveloppe : 100 h · engagé 30 h · restant 1 h 15", DemandesAValider.resumeEnveloppe(e))
        assertEquals("accordee", assertNotNull(DemandesAValider.decision("accordee", 3, null, "", false, 8)).decision)
        assertNull(DemandesAValider.decision("accordee", 3, null, "", true, 8, " "))
        assertNotNull(DemandesAValider.decision("accordee", 3, null, "", true, 8, "Remplacement urgent")).also {
            assertTrue(it.confirmerDepassement); assertEquals("Remplacement urgent", it.motifDepassement); assertNull(it.motif)
        }
        assertNull(DemandesAValider.decision("refusee", 3, null, "", false, 8))
        assertEquals("budget", assertNotNull(DemandesAValider.decision("refusee", 3, "budget", "", true, 8)).motif)
        assertNull(DemandesAValider.decision("refusee", 3, "Hors budget", "", false, 8))
        assertEquals("budget", assertNotNull(DemandesAValider.decision("refusee", 3, "budget", "", false, 8)).motif)
        assertEquals(4, assertNotNull(DemandesAValider.decision("accordee_partiellement", 3, "volume_excessif", "1", false, 8)).volumeQuarts)
        assertNull(DemandesAValider.decision("accordee_partiellement", 3, "volume_excessif", "2", false, 8))
        assertNull(DemandesAValider.decision("accordee_partiellement", 3, null, "1", false, 8))
        // Accord partiel : le dépassement se juge sur le volume accordé, pas sur le volume demandé.
        assertFalse(DemandesAValider.depasse(l, e.copy(restantQuarts = 4), 4))
        assertTrue(DemandesAValider.depasse(l, e.copy(restantQuarts = 3), 4))
        assertEquals("Budget", DemandesAValider.libelleMotif("budget"))
        assertEquals("DEM-9 · Remplacement", DemandesAValider.titreHse(l.copy(motif = "Remplacement")))
        assertFalse(DemandesAValider.noteCopies("", false))
        assertTrue(DemandesAValider.noteCopies("", true))
        assertFalse(DemandesAValider.noteCopies("x".repeat(301), true))
    }

    @Test
    fun copies_et_periodes_de_stage() {
        val c = LigneCopies("1", "DEM-7", "a_valider", "A4", true, true, false, 120, 30, "2027-03-12", true, "Martin Claire")
        assertEquals("DEM-7 · Martin Claire", DemandesAValider.titreCopies(c))
        assertEquals("120 copie(s) A4 couleur · recto verso · pour le 12/03/2027 · délai court", DemandesAValider.detailCopies(c))
        assertEquals("À valider", DemandesAValider.libelleEtatCopies("a_valider"))
        val p = PeriodeStage("1", "obs", "Observation 3e", "2027-02-01", "2027-02-05", "collective", null, "publiee", listOf(PublicPeriodeStage(classeId = "c"), PublicPeriodeStage(classeId = "d")))
        assertEquals("Du 01/02/2027 au 05/02/2027 · collective · Publiée · 2 classe(s)", PeriodesStage.detail(p))
        val l = PeriodesStage.ordonner(listOf(p.copy(etat = "fermee", du = "2026-01-01"), p.copy(etat = "brouillon"), p))
        assertEquals(listOf("publiee", "brouillon", "fermee"), l.map { it.etat })
    }

    @Test
    fun requetes_et_cles() = runTest {
        val etat = """{"id":"1","numero":"DEM-1","statut":"annulee","version":3}"""
        val hse = """{"decision":"accordee","volume_accorde_quarts":8,"seances_transmises":0,"depassement_enveloppe":false}"""
        val s = FauxServeur(
            mapOf(
                "POST /demandes/1/annuler" to ReponseHttp(200, etat),
                "POST /demandes/1/prendre" to ReponseHttp(200, etat),
                "POST /demandes/hse/1/decider" to ReponseHttp(200, hse),
                "POST /demandes/copies/1/valider" to ReponseHttp(200, etat),
            ),
        )
        val c = client(s)
        c.annulerDemande("1", 2, "k1")
        c.prendreDemandeFile("1", 1, "k2")
        c.deciderHse("1", DecisionHseBody("refusee", motif = "Hors budget", version = 4), "k3")
        c.validerCopies("1", false, " Trop long ", "k4")
        assertEquals("""{"version":2}""", s.recues[0].corps)
        assertEquals("k1", s.recues[0].entetes["Idempotency-Key"])
        assertEquals("""{"version":1}""", s.recues[1].corps)
        assertTrue(s.recues[2].corps!!.contains(""""decision":"refusee"""") && s.recues[2].corps!!.contains(""""version":4"""))
        assertEquals("""{"accepter":false,"note":"Trop long"}""", s.recues[3].corps)
        assertTrue(Demandes.intention("annuler", "1") != Demandes.intention("prendre", "1"))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        val id = "00000000-0000-0000-0000-000000000001"
        ContratModule.verifier(
            "demandes",
            mapOf(
                "guichet" to { c -> c.guichetDemandes() },
                "mes_demandes" to { c -> c.mesDemandes() },
                "detail" to { c -> c.demandeDetail(id) },
                "file" to { c -> c.maFileDemandes() },
                "deposer" to { c -> c.deposerDemande(DepotDemandeBody("n", "Objet")) },
                "annuler" to { c -> c.annulerDemande(id, 1) },
            ),
        )
        ContratModule.verifier(
            "demandes_a_valider",
            mapOf(
                "hse" to { c -> c.hseADecider() },
                "enveloppe" to { c -> c.enveloppeHse() },
                "decider_hse" to { c -> c.deciderHse(id, DecisionHseBody("accordee", version = 1)) },
                "copies" to { c -> c.copiesAValider() },
                "valider_copies" to { c -> c.validerCopies(id, true, null) },
            ),
        )
        ContratModule.verifier("stages_periodes", mapOf("periodes" to { c -> c.periodesStage() }))
    }
}
