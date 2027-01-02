package fr.scolia.mobile.core

import java.time.LocalDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

class GestesPersonnelTest {
    private val passage = PassageJour("1", "Durand", "Lou", visibleFamille = true, familleInformation = "a_informer")

    @Test
    fun jamais_d_avis_pour_un_passage_confidentiel_ni_deux_fois() {
        assertTrue(GestesPersonnel.peutInformer(passage))
        assertTrue(!GestesPersonnel.peutInformer(passage.copy(visibleFamille = false)))
        assertTrue(!GestesPersonnel.peutInformer(passage.copy(familleInformation = "informee")))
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
