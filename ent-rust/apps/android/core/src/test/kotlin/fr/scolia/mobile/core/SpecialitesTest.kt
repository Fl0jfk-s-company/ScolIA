package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlinx.coroutines.runBlocking

/** Spécialités : contrat `contrat/mobile/specialites/` et règles d'affichage. */
class SpecialitesTest {
    @Test
    fun contrat() = runBlocking {
        ContratModule.verifier(
            "specialites",
            mapOf(
                "ecran" to { c -> assertEquals("Durand Léa", c.specialites().campagnes.single().eleves.single().nom) },
                "choisir" to { c -> c.choisirSpecialite("e", "s", "k") },
                "retirer" to { c -> c.retirerSpecialite("e", "s", "k") },
                "valider" to { c -> c.validerSpecialites("camp", "e", true, "k") },
            ),
        )
    }

    @Test
    fun regles_d_affichage() {
        val creneau = CreneauSpecialite("s1", "NSI", jour = "2027-01-25", debut = "09:00", fin = "10:00", places = 2, pris = 2)
        val libre = creneau.copy(id = "s2", pris = 0)
        val c = CampagneSpecialites("c", "t", minChoix = 1, maxChoix = 2, ouverte = true, creneaux = listOf(creneau, libre))
        val e = EleveSpecialites("e", "n", "2A")
        assertEquals("NSI, 25/01 de 09:00 à 10:00", Specialites.libelle(creneau))
        assertEquals("complet", Specialites.places(creneau))
        assertEquals(listOf(libre), Specialites.proposables(c, e))
        assertFalse(Specialites.validable(c, e))
        assertTrue(Specialites.validable(c, e.copy(choisis = listOf("s2"))))
        assertTrue(Specialites.proposables(c, e.copy(valide = true)).isEmpty())
        assertTrue(RegistreModules.declarations.any { it.module == Specialites.MODULE })
    }
}
