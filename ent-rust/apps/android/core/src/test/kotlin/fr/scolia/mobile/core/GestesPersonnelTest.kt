package fr.scolia.mobile.core

import java.time.LocalDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class GestesPersonnelTest {
    // Le serveur rend toujours `visible_famille` à faux : le bouton n'en dépend pas.
    private val passage = PassageJour("1", "Durand", "Lou", visibleFamille = false, familleInformation = "a_informer")

    @Test
    fun l_avis_est_propose_une_seule_fois() {
        assertTrue(GestesPersonnel.peutInformer(passage))
        assertTrue(!GestesPersonnel.peutInformer(passage.copy(familleInformation = "informee")))
    }

    @Test
    fun le_compte_rendu_dit_qui_a_ete_avise() {
        assertEquals("Avisé(s), sans détail médical : A, B.", GestesPersonnel.compteRenduAvis(AvisFamille(listOf("A", "B"))))
        assertTrue(GestesPersonnel.compteRenduAvis(AvisFamille(personneAAviser = true)).startsWith("Personne n'a pu"))
        assertEquals("L'avis avait déjà été envoyé.", GestesPersonnel.compteRenduAvis(AvisFamille()))
    }

    @Test
    fun annee_scolaire_heures_et_remarque() {
        assertEquals(LocalDate.of(2026, 9, 1), GestesPersonnel.debutAnnee(LocalDate.of(2027, 1, 5)))
        assertEquals(LocalDate.of(2027, 9, 1), GestesPersonnel.debutAnnee(LocalDate.of(2027, 9, 1)))
        assertEquals("2 h 05 (3 séance(s))", GestesPersonnel.detailHeures(HeuresIntervenant("a", "X", 3, 125)))
        assertNull(GestesPersonnel.remarque("plainte", " a "))
        assertEquals("Froid", GestesPersonnel.remarque("plainte", " Froid ")!!.texte)
        val s = SortieAnticipee("e", "Lou", "17:00:00", "15:00:00", "15:10:00", "Professeur absent")
        assertEquals("Fin prévue à 17:00, ramenée à 15:00. Peut sortir à 15:10", GestesPersonnel.detailSortie(s))
    }
}
