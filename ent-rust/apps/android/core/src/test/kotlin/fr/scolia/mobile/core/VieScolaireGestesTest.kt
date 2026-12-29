package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull

/** Signalement de harcèlement, punitions, objets confisqués et fiche d'urgence (socles 13 et 34). */
class VieScolaireGestesTest {
    private fun visible(d: DeclarationModule, profil: Profil, vararg droits: Droit) =
        d.visiblePour(ContexteModule(profil, droits.toList(), false, emptySet()))

    @Test
    fun visibilite_selon_le_profil_et_les_droits() {
        Profil.entries.forEach { assertEquals(true, visible(SignalementHarcelement.DECLARATION, it)) }
        val donner = Droit("punitions.donner", "mes_classes")
        val retenues = Droit("discipline.retenues.gerer", "etablissement")
        val urgence = Droit("sante.urgence.ouvrir", "etablissement")
        assertEquals(true, visible(Confiscations.DECLARATION, Profil.PERSONNEL, donner))
        assertEquals(false, visible(Confiscations.DECLARATION, Profil.FAMILLE, donner))
        assertEquals(true, visible(MesPunitions.DECLARATION, Profil.PERSONNEL, retenues))
        assertEquals(false, visible(MesPunitions.DECLARATION, Profil.PERSONNEL, Droit("discipline.retenues.gerer", "mes_classes")))
        assertEquals(true, visible(FicheUrgenceEleve.DECLARATION, Profil.PERSONNEL, urgence))
        assertEquals(false, visible(FicheUrgenceEleve.DECLARATION, Profil.PERSONNEL, donner))
    }

    @Test
    fun saisies_bornees() {
        assertNull(SignalementHarcelement.erreur("menace", "trajet", "Des faits"))
        assertEquals("Choisissez de quoi il s'agit.", SignalementHarcelement.erreur(null, "trajet", "x"))
        assertEquals("Indiquez où cela se passe.", SignalementHarcelement.erreur("menace", null, "x"))
        assertEquals("Racontez les faits.", SignalementHarcelement.erreur("menace", "trajet", "  "))
        assertEquals("Récit : 4000 caractères au plus.", SignalementHarcelement.erreur("menace", "trajet", "a".repeat(4001)))
        assertNull(Confiscations.erreur("e", "telephone", ""))
        assertEquals("Choisissez l'élève.", Confiscations.erreur(null, "telephone", ""))
        assertEquals("Description : 200 caractères au plus.", Confiscations.erreur("e", "telephone", "a".repeat(201)))
        for (o in listOf("autre", "objet_dangereux")) {
            assertEquals("Décrivez l'objet.", Confiscations.erreur("e", o, "  "))
            assertNull(Confiscations.erreur("e", o, "un briquet"))
        }
    }

    @Test
    fun vie_scolaire_rend_les_objets_sans_droit_de_confisquer() {
        assertEquals(true, visible(Confiscations.DECLARATION, Profil.PERSONNEL, Droit("discipline.retenues.gerer", "etablissement")))
        assertEquals(false, visible(Confiscations.DECLARATION, Profil.PERSONNEL, Droit("discipline.retenues.gerer", "mes_classes")))
        assertEquals(false, visible(Confiscations.DECLARATION, Profil.PERSONNEL))
    }

    @Test
    fun fiche_urgence_dit_qui_ne_peut_pas_venir_chercher() {
        assertEquals("A. Roy · Mère · peut venir le chercher", FicheUrgenceEleve.detailPersonne(PersonneAPrevenir("A. Roy", "mere", peutRecuperer = true)))
        assertEquals("B. Roy · Père · ne peut pas venir le chercher", FicheUrgenceEleve.detailPersonne(PersonneAPrevenir("B. Roy", "pere")))
        assertEquals("voisine", FicheUrgenceEleve.libelleRelation("voisine"))
    }

    @Test
    fun punitions_non_faites_en_tete() {
        fun p(id: String, etat: String) = PunitionMienne(id, "A", "Devoir", etat, donneeLe = "2026-12-01T00:00:00Z")
        val tri = MesPunitions.trier(listOf(p("1", "effectuee"), p("2", "donnee"), p("3", "non_effectuee"), p("4", "annulee")))
        assertEquals(listOf("3", "2", "1", "4"), tri.map { it.id })
    }

    @Test
    fun cle_gardee_quand_la_demande_a_deja_abouti() = runTest {
        var n = 0
        val cles = ClesIntention { "k${++n}" }
        val vues = mutableListOf<String>()
        repeat(2) {
            runCatching { cles.executer("x") { c -> vues += c; throw ErreurApi.Refus(409, "déjà reçue", "idempotence.non_rejouable") } }
        }
        assertEquals(listOf("k1", "k1"), vues)
    }

    @Test
    fun numero_composable() {
        assertEquals("+33600000000", FicheUrgenceEleve.composable("+33 6 00 00 00 00"))
        assertNull(FicheUrgenceEleve.composable("--"))
    }

    @Test
    fun fixtures_du_signalement() = runTest {
        ContratModule.verifier(
            "signalement_harcelement",
            mapOf(
                "signaler" to { c -> assertEquals("SIG-2026-001", c.signalerHarcelement(SaisieSignalement("menace", "trajet", "Faits")).numero) },
                "miens" to { c -> assertEquals(1, c.mesSignalementsHarcelement().size) },
            ),
        )
    }

    @Test
    fun fixtures_des_punitions() = runTest {
        ContratModule.verifier(
            "mes_punitions",
            mapOf(
                "miennes" to { c -> assertEquals("Lina Durand", c.mesPunitions().single().eleveNom) },
                "a_suivre" to { c -> assertEquals("non_effectuee", c.punitionsASuivre().single().etat) },
                "effectuee" to { c -> c.marquerPunitionFaite("p") },
            ),
        )
    }

    @Test
    fun fixtures_des_confiscations() = runTest {
        ContratModule.verifier(
            "confiscations",
            mapOf(
                "liste" to { c -> assertEquals("telephone", c.objetsConfisques().single().objet) },
                "confisquer" to { c -> c.confisquerObjet(SaisieConfiscation("e", "telephone", null, "famille")) },
                "rendre" to { c -> c.rendreObjet("o", "famille") },
            ),
        )
    }

    @Test
    fun fixtures_de_la_fiche_d_urgence() = runTest {
        ContratModule.verifier(
            "fiche_urgence",
            mapOf("ouvrir" to { c -> assertEquals("Allergie aux arachides", c.ouvrirFicheUrgence("e", "malaise").contraintes.single().libelle) }),
        )
    }
}
