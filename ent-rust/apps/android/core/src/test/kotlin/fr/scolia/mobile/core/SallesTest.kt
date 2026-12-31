package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Réservation de salles : forme de la saisie, série, déplacement, compte rendu et routes appelées. */
class SallesTest {
    private val saisie = Salles.Saisie("s1", "2026-12-07", "14h", "15:30", " Atelier ", semaines = 2, jusquau = "2026-12-21")

    @Test
    fun saisie_controlee_et_serie_composee() {
        assertNull(Salles.erreur(saisie))
        val d = Salles.demande(saisie)
        assertEquals("14:00:00" to "15:30:00", d.heureDebut to d.heureFin)
        assertEquals(SerieSalle(listOf(1), 2, "2026-12-21"), d.serie)
        assertTrue(Salles.erreur(saisie.copy(fin = "13:00"))!!.contains("fin"))
        assertTrue(Salles.erreur(saisie.copy(jusquau = ""))!!.contains("répéter"))
        assertTrue(Salles.erreur(saisie.copy(salleId = null))!!.contains("salle"))
        // Une série se déplace sans changer de date.
        assertNull(Salles.deplacement(saisie, serie = true).jour)
        assertEquals("2026-12-07", Salles.deplacement(saisie, serie = false).jour)
    }

    @Test
    fun serie_en_conflit_dit_les_dates_et_ce_qui_reste_libre() {
        val r = RapportSalle(false, listOf(OccurrenceSalle("2026-12-07"), OccurrenceSalle("2026-12-14", "déjà réservée")))
        assertEquals(1, Salles.datesLibres(r))
        assertEquals("Rien n'est réservé : 14/12 : déjà réservée", Salles.resume(r))
        assertEquals("Réservation modifiée.", Salles.resume(RapportSalle(true, listOf(OccurrenceSalle("2026-12-07"))), deplacement = true))
    }

    @Test
    fun annulation_et_recherche_de_collegue() {
        assertTrue(Salles.erreurAnnulation(false, " ")!!.contains("motif"))
        assertNull(Salles.erreurAnnulation(true, ""))
        assertNull(Salles.erreurAnnulation(false, "Travaux"))
        val l = listOf(Collegue("1", "Hélène Le-Goff"), Collegue("2", "Paul Martin"))
        assertEquals(listOf("1"), Salles.filtrerCollegues(l, "goff hele").map { it.id })
        assertEquals(2, Salles.filtrerCollegues(l, "").size)
    }

    @Test
    fun deplace_et_annule_sur_les_bonnes_routes() = runTest {
        val s = FauxServeur(
            mapOf(
                "POST /agenda/reservations/r1/modifier" to ReponseHttp(200, """{"ecrit":true,"occurrences":[{"jour":"2026-12-07"}]}"""),
                "POST /agenda/reservations/r1/annuler" to ReponseHttp(200, "1"),
            ),
        )
        val c = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle" })
        assertTrue(c.deplacerReservation("r1", Salles.deplacement(saisie, serie = false)).ecrit)
        c.annulerReservation("r1", serie = true)
        assertTrue(s.recues[1].corps!!.contains("\"serie\""))
    }

    @Test
    fun rechercheDeSalleLibre() {
        assertEquals(RechercheSalle("2026-12-07", "14:00:00", "15:30:00"), Salles.recherche("2026-12-07", "14h", "15:30"))
        assertNull(Salles.recherche("2026-12-07", "15:00", "14:00"))
        assertEquals("12 places · sur validation", Salles.libelleDispo(SalleDispo("s1", "B12", 12, mode = "sur_validation")))
    }
}
