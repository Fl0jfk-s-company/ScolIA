package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/** Sorties et voyages, côté famille et élève (socle 42, lecture seule). */
class SortiesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private val sorties = """[
      {"sortie_id":"s2","titre":"Séjour à Londres","debut":"2026-06-20T05:00:00Z","fin":"2026-06-23T16:00:00Z","destination":"etranger","destination_libelle":"Londres","point_rendez_vous":"Parking du lycée","etat":"ouverte","enfant_prenom":"Léa","etat_participant":"inscrit"},
      {"sortie_id":"s1","titre":"Musée d'histoire","debut":"2026-06-18T06:30:00Z","fin":"2026-06-18T15:00:00Z","destination":"proximite","destination_libelle":null,"point_rendez_vous":null,"etat":"prete","enfant_prenom":"Tom","etat_participant":"pret"},
      {"sortie_id":"s1","titre":"Musée d'histoire","debut":"2026-06-18T06:30:00Z","fin":"2026-06-18T15:00:00Z","destination":"proximite","etat":"prete","enfant_prenom":"Alice","etat_participant":"bloque"}]"""

    @Test
    fun module_pour_la_famille_et_l_eleve() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(MODULE_SORTIES))
        assertTrue(Capacites.espacePour(me("eleve", "el1"), emptyList()).contient(MODULE_SORTIES))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("cahier.ecrire", "mes_classes"))).contient(MODULE_SORTIES))
        assertEquals(Module.PROFIL, Capacites.espacePour(me("parent"), emptyList()).modules.last())
    }

    @Test
    fun lecture_et_ordre() = runTest {
        val s = FauxServeur(mapOf("GET /voyages/famille" to ReponseHttp(200, sorties)))
        val l = Sorties.ordonner(client(s).sortiesFamille())
        assertEquals(3, l.size)
        // Par départ, puis par prénom à égalité.
        assertEquals(listOf("Alice", "Tom", "Léa"), l.map { it.enfantPrenom })
    }

    @Test
    fun heures_de_paris_et_periodes() {
        // Juin : Paris est en UTC+2 ; décembre : UTC+1.
        assertEquals("18/06/2026 à 08:30", Sorties.dateHeure("2026-06-18T06:30:00Z"))
        assertEquals("18/06/2026 à 08:30", Sorties.dateHeure("2026-06-18T06:30:00.123456Z"))
        assertEquals("15/12/2026 à 10:00", Sorties.dateHeure("2026-12-15T09:00:00Z"))
        assertEquals("illisible", Sorties.dateHeure("illisible"))
        assertEquals("18/06/2026 de 08:30 à 17:00", Sorties.periode("2026-06-18T06:30:00Z", "2026-06-18T15:00:00Z"))
        assertEquals("Du 20/06/2026 à 07:00 au 23/06/2026 à 18:00", Sorties.periode("2026-06-20T05:00:00Z", "2026-06-23T16:00:00Z"))
    }

    @Test
    fun details_et_complements() = runTest {
        val s = FauxServeur(mapOf("GET /voyages/famille" to ReponseHttp(200, sorties)))
        val l = Sorties.ordonner(client(s).sortiesFamille())
        assertEquals("Musée d'histoire — Alice", Sorties.titre(l[0]))
        assertEquals("18/06/2026 de 08:30 à 17:00 · Sortie de proximité · Prête au départ", Sorties.detail(l[0]))
        assertEquals(listOf("Alice : Dossier à compléter"), Sorties.complements(l[0]))
        assertEquals("Du 20/06/2026 à 07:00 au 23/06/2026 à 18:00 · Londres · Inscriptions ouvertes", Sorties.detail(l[2]))
        assertEquals(listOf("Rendez-vous : Parking du lycée", "À l'étranger", "Léa : Inscrit"), Sorties.complements(l[2]))
    }

    @Test
    fun libelles_connus_et_inconnus() {
        assertEquals("Sur liste d'attente", Sorties.libelleParticipant("liste_attente"))
        assertEquals("Remis à la famille", Sorties.libelleParticipant("remis"))
        assertEquals("autre", Sorties.libelleParticipant("autre"))
        assertEquals("Proposé : inscription à confirmer", Sorties.libelleParticipant("propose"))
        assertEquals("En cours", Sorties.libelleEtatSortie("en_cours"))
        assertEquals("Pays frontalier", Sorties.libelleDestination("frontalier"))
    }

    @Test
    fun detail_famille_limite_aux_champs_famille() = runTest {
        val s = FauxServeur(mapOf("GET /voyages/famille/s2" to ReponseHttp(200, """{"sortie_id":"s2","titre":"Séjour à Londres","objectifs":"Pratiquer l'anglais","nature":"facultative","forme":"voyage","destination":"etranger","pays":"Royaume-Uni","destination_libelle":"Londres","programme_libelle":"Visites et cours","debut":"2026-06-20T05:00:00Z","fin":"2026-06-23T16:00:00Z","point_rendez_vous":"Parking du lycée","consignes_transport":"Car à 6 h","etat":"ouverte","inscription_limite":"2026-06-05","paiement_modalites":"Trois chèques à l'ordre de l'association","prix_centimes":45050,"cheques_vacances":true,"places_restantes":3,"documents_demandes":["autorisation_participation","autorisation_soins","droit_image"],"etapes":[{"type":"depart","debut":"2026-06-20T05:00:00Z","fin":null,"lieu":"Lycée"},{"type":"visite","debut":"2026-06-21T08:00:00Z","fin":null,"lieu":null}]}""")))
        val d = client(s).detailSortieFamille("s2")
        assertEquals(
            listOf(
                "Du 20/06/2026 à 07:00 au 23/06/2026 à 18:00", "Londres (Royaume-Uni)", "Sortie facultative",
                "Objectifs : Pratiquer l'anglais", "Programme : Visites et cours", "Rendez-vous : Parking du lycée",
                "Transport : Car à 6 h", "Coût : 450,50 € (chèques-vacances acceptés)",
                "Paiement : Trois chèques à l'ordre de l'association", "Inscriptions jusqu'au 05/06/2026", "3 places restantes",
                "Documents demandés : Autorisation de participation, Autorisation de soins, Droit à l'image",
            ),
            Sorties.lignesDetail(d),
        )
        assertEquals(listOf("20/06/2026 à 07:00 · Départ · Lycée", "21/06/2026 à 10:00 · Visite"), d.etapes.map { Sorties.ligneEtape(it) })
    }

    @Test
    fun prix_et_places() {
        assertEquals("Prix non annoncé", Sorties.prix(null))
        assertEquals("0,05 €", Sorties.prix(5))
        assertEquals("12,00 €", Sorties.prix(1200))
        assertEquals("Complet", Sorties.placesRestantes(0))
        assertEquals("1 place restante", Sorties.placesRestantes(1))
        assertEquals(null, Sorties.placesRestantes(null))
    }
}
