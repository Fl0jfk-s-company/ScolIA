package fr.scolia.mobile.core

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class AppelsVoyageTest {
    private fun journal(): JournalAppelsVoyage {
        var n = 0
        return JournalAppelsVoyage({ "cle-${++n}" }, { "2026-12-20T10:00:00Z" })
    }

    private val fiche = FicheAppelVoyage(
        sortieId = "s1", titre = "Londres", etat = "en_cours", debut = "2026-12-18T06:00:00Z", fin = "2026-12-21T18:00:00Z",
        etapes = listOf(EtapeFiche("e2", 2, "visite"), EtapeFiche("e1", 3, "transport", appelRequis = true)),
        participants = listOf(ParticipantFiche("p1", "Durand", "Léa"), ParticipantFiche("p2", "Martin", "Tom")),
    )

    @Test
    fun appelNoteEnAttentePuisRetireApresReponse() {
        val j = journal()
        val a = j.noter("s1", "e1", listOf("p1", "p1"))
        assertEquals(listOf("p1"), a.presents)
        assertEquals(1, j.nbEnAttente())
        val b = j.appliquerReponse("s1", listOf(ResultatAppelEtape(a.cleClient, accepte = true, differe = true, absentsIds = listOf("p2"))))
        assertEquals(0, j.nbEnAttente())
        assertEquals(1, b.envoyes)
        assertEquals(1, b.differes)
        assertEquals(listOf("p2"), b.absentsIds)
    }

    @Test
    fun uneCoupureGardeLesAppelsEtUnRefusEstRapporte() {
        val j = journal()
        val a1 = j.noter("s1", "e1", listOf("p1"))
        val a2 = j.noter("s1", "e9", listOf("p1"))
        val b = j.appliquerReponse("s1", listOf(ResultatAppelEtape(a2.cleClient, accepte = false, erreur = "etape_inconnue")))
        assertEquals(listOf(a1), j.enAttente("s1"))
        assertEquals(0, b.envoyes)
        assertEquals(listOf("étape inconnue"), b.refuses)
        assertTrue(AppelsVoyage.libelleBilan(b).contains("refusé : étape inconnue"))
    }

    @Test
    fun lotBorneEtOrdreDeSaisie() {
        val j = journal()
        repeat(60) { j.noter("s1", "e1", emptyList()) }
        val lot = assertNotNull(j.lot("s1"))
        assertEquals(AppelsVoyage.LOT_MAX, lot.size)
        assertEquals("cle-1", lot.first().cleClient)
        assertNull(j.lot("autre"))
    }

    @Test
    fun unRefusResteGardeSeRefaitOuSAbandonne() {
        val j = journal()
        val a = j.noter("s1", "e1", listOf("p1", "p2"))
        j.appliquerReponse("s1", listOf(ResultatAppelEtape(a.cleClient, accepte = false, erreur = "participant_inconnu")))
        assertEquals(1, j.refuses("s1").size)
        assertEquals(0, j.nbEnAttente())
        assertFalse(j.estVide())
        assertNull(j.lot("s1"))
        val k = journal()
        k.importer(j.exporter())
        assertEquals(j.refuses("s1"), k.refuses("s1"))
        j.refaire("s1", a.cleClient, listOf("p1"))
        assertEquals(listOf("p1"), j.lot("s1")!!.single().presents)
        assertEquals(a.faitLe, j.lot("s1")!!.single().faitLe)
        j.abandonner("s1", a.cleClient)
        assertTrue(j.estVide())
    }

    @Test
    fun envoiDeToutLeJournalGardeToutSurErreur() = kotlinx.coroutines.test.runTest {
        val j = journal()
        j.noter("s1", "e1", listOf("p1"))
        j.noter("s2", "e2", listOf("p1"))
        // La première sortie est refusée en bloc (409) : la seconde part quand même.
        val e = j.envoyerEnAttente({ sortie, lot ->
            if (sortie == "s1") throw ErreurApi.Refus(409, "L'appel d'étape se fait pendant la sortie.")
            lot.map { ResultatAppelEtape(it.cleClient, accepte = true) }
        })
        assertNotNull(e.erreur)
        assertEquals(1, e.bilans["s2"]!!.envoyes)
        assertEquals(1, j.nbEnAttente())
        val coupure = j.envoyerEnAttente({ _, _ -> throw ErreurApi.HorsLigne(null) })
        assertTrue(coupure.coupure)
        assertEquals(1, j.nbEnAttente())
    }

    @Test
    fun exportImportRoundTripEtEffacement() {
        val j = journal()
        j.noter("s1", "e1", listOf("p1"))
        val k = journal()
        k.importer(j.exporter())
        assertEquals(j.enAttente("s1"), k.enAttente("s1"))
        k.toutEffacer()
        assertEquals(0, k.nbEnAttente())
    }

    @Test
    fun ficheGardeeJusquAuLendemainDeLaFinMaisPas14JoursAuDela() {
        val maintenant = java.time.Instant.parse("2026-12-19T08:00:00Z").toEpochMilli()
        val e = AppelsVoyage.entreeFiche(fiche, "{}", maintenant)
        assertFalse(e.echue(maintenant + 2 * 24 * 3600 * 1000L))
        assertTrue(e.echue(java.time.Instant.parse("2026-12-23T00:00:00Z").toEpochMilli()))
        val longue = AppelsVoyage.entreeFiche(fiche.copy(fin = "2027-06-01T00:00:00Z"), "{}", maintenant)
        assertTrue(longue.echue(maintenant + 15 * 24 * 3600 * 1000L))
        assertFalse(longue.echue(maintenant + 13 * 24 * 3600 * 1000L))
    }

    @Test
    fun absentsEtConfirmation() {
        assertEquals(listOf("Tom"), AppelsVoyage.absents(fiche, listOf("p1")).map { it.prenom })
        assertNull(AppelsVoyage.confirmation(0))
        assertTrue(AppelsVoyage.confirmation(2)!!.startsWith("2 élèves"))
        assertEquals(listOf("e1", "e2"), AppelsVoyage.etapesTriees(fiche).map { it.id })
    }

    @Test
    fun appelPossibleSeulementPreteOuEnCoursAvecDetail() {
        fun v(etat: String, d: Boolean) = VoyageResume(id = "x", titre = "t", debut = "", fin = "", etat = etat, accesDetail = d)
        assertTrue(AppelsVoyage.appelPossible(v("en_cours", true)))
        assertTrue(AppelsVoyage.appelPossible(v("prete", true)))
        assertFalse(AppelsVoyage.appelPossible(v("en_cours", false)))
        assertFalse(AppelsVoyage.appelPossible(v("ouverte", true)))
    }
}

class AppelsVoyageIndexTest {
    @Test
    fun indexAllerRetourEtTolerantAuxDonneesIllisibles() {
        val l = listOf("s1" to "Londres", "s2" to "Rome")
        assertEquals(l, AppelsVoyage.decoderIndex(AppelsVoyage.encoderIndex(l)))
        assertEquals(emptyList(), AppelsVoyage.decoderIndex("pas du json"))
    }
}
