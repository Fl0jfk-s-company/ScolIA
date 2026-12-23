package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import java.time.LocalDate
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Rendre un travail en ligne (cahier de textes, socle 20, C5). */
class RemiseCopieTest {
    private fun me(role: String, eleveId: String? = null) = Me("u", "x@y.fr", "e", role, eleveId, 1, "complete", "passkey", "mobile", false)

    private fun ligne(id: String, genre: String = "travail", rendu: String? = "en_ligne", jour: String = "2026-12-21", heure: String? = "18:00", statut: String? = "a_faire", prolonge: Boolean = false) =
        LigneAgendaRemise(genre, id, "Potions", "Fiche $id", jour, heure, rendu, statut, prolonge)

    private fun remise(etat: String = "brouillon", peut: Boolean = true, nbDepots: Int = 0, retour: RetourCopie? = null) = RemiseLue(
        travailId = "t1", titre = "Fiche de potions", etat = etat, statut = "a_faire", echeanceJour = "2026-12-21", echeanceHeure = "18:00:00",
        peutDeposer = peut, raisonFermeture = if (peut) null else "Le dépôt est clos.", brouillon = BrouillonCopie("Début", null),
        depots = if (nbDepots > 0) listOf(AccuseCopie(1, "2026-12-21", "17:42:05", texte = "Réponse déposée", courant = true)) else emptyList(),
        nbDepots = nbDepots, retour = retour,
    )

    @Test
    fun module_pour_l_eleve_seulement() {
        assertTrue(Capacites.espacePour(me("eleve", "x1"), emptyList()).contient(RemiseCopie.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(RemiseCopie.MODULE), "la famille ne lit jamais les dépôts")
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("absences.lire", "mes_classes"))).contient(RemiseCopie.MODULE))
    }

    @Test
    fun travaux_a_rendre_en_ligne_dans_l_ordre() {
        val a = AgendaRemises(
            listOf(
                ligne("c", jour = "2026-12-23"),
                ligne("a", jour = "2026-12-21", heure = "08:00"),
                ligne("b", jour = "2026-12-21", heure = "18:00"),
                ligne("eval", genre = "evaluation"),
                ligne("classe", rendu = "en_classe"),
                ligne("rien", rendu = "aucun"),
            ),
        )
        assertEquals(listOf("a", "b", "c"), RemiseCopie.aRendre(a).map { it.id })
        assertEquals("2026-12-04" to "2027-01-15", RemiseCopie.periode(LocalDate.of(2026, 12, 18)))
    }

    @Test
    fun lignes_et_dates_en_clair() {
        assertEquals("Potions · À rendre · pour le 21/12/2026 à 18h00", RemiseCopie.detail(ligne("a")))
        assertEquals("Potions · En retard · pour le 21/12/2026 · délai accordé", RemiseCopie.detail(ligne("a", heure = null, statut = "en_retard", prolonge = true)))
        assertEquals("À rendre avant le 21/12/2026 à 18h00", RemiseCopie.echeance(remise()))
        assertEquals("Brouillon enregistré, pas encore déposé", RemiseCopie.libelleEtat("brouillon"))
        assertEquals("Retour disponible", RemiseCopie.libelleStatut("retour_disponible"))
        assertEquals("Dépôt n° 1 reçu le 21/12/2026 à 17h42", RemiseCopie.accuse(AccuseCopie(1, "2026-12-21", "17:42:05")))
        assertEquals("Dépôt n° 2 reçu le 21/12/2026 à 18h05 (en retard)", RemiseCopie.accuse(AccuseCopie(2, "2026-12-21", "18:05:00", enRetard = true)))
        assertEquals("illisible", RemiseCopie.jour("illisible"))
    }

    @Test
    fun saisie_validee_avant_envoi() {
        assertEquals("Écrivez votre réponse avant de la déposer.", RemiseCopie.erreurTexte("  "))
        assertNull(RemiseCopie.erreurTexte("Ma réponse"))
        assertNotNull(RemiseCopie.erreurTexte("x".repeat(RemiseCopie.TEXTE_MAX + 1)))
        assertNull(RemiseCopie.corps("", "", pourDepot = true), "un dépôt vide est refusé")
        assertEquals(CorpsCopie(null, null), RemiseCopie.corps("  ", "", pourDepot = false), "un brouillon vide est permis")
        assertEquals(CorpsCopie("Ma réponse", "Merci"), RemiseCopie.corps(" Ma réponse ", " Merci ", pourDepot = true))
        assertEquals(CorpsCopie("Ma réponse", null), RemiseCopie.corps("Ma réponse", "  ", pourDepot = true))
        assertNull(RemiseCopie.corps("ok", "x".repeat(RemiseCopie.COMMENTAIRE_MAX + 1), pourDepot = true))
        assertNotNull(RemiseCopie.erreurDelai("x".repeat(RemiseCopie.MESSAGE_DELAI_MAX + 1)))
        assertEquals("Début", RemiseCopie.texteInitial(remise()))
        assertEquals("Réponse déposée", RemiseCopie.texteInitial(remise().copy(brouillon = null, nbDepots = 1, depots = listOf(AccuseCopie(1, courant = true, texte = "Réponse déposée")))))
        assertTrue(RemiseCopie.confirmationDepot(remise(nbDepots = 1)).contains("remplacera le précédent"))
        assertFalse(RemiseCopie.confirmationDepot(remise()).contains("remplacera"))
        val avecFichiers = remise(nbDepots = 1).let { it.copy(depots = listOf(it.depots[0].copy(nbFichiers = 2))) }
        assertTrue(RemiseCopie.confirmationDepot(avecFichiers).contains("2 fichier(s)"))
        assertFalse(RemiseCopie.confirmationDepot(remise(nbDepots = 1)).contains("fichier(s)"))
        assertTrue(RemiseCopie.brouillonPossible(remise("brouillon")))
        assertTrue(RemiseCopie.brouillonPossible(remise("a_refaire")))
        assertFalse(RemiseCopie.brouillonPossible(remise("deposee")))
        assertEquals("copie:t1:", RemiseCopie.famille("t1"))
    }

    @Test
    fun retour_sans_note_inventee() {
        assertEquals("15,5 / 20", RemiseCopie.note(RetourCopie(noteValeur = 15.5, noteSur = 20.0)))
        assertEquals("12 / 20", RemiseCopie.note(RetourCopie(noteValeur = 12.0, noteSur = 20.0)))
        assertEquals("Dispensé", RemiseCopie.note(RetourCopie(noteStatut = "dispense")))
        assertNull(RemiseCopie.note(RetourCopie(commentaire = "Bon travail")), "pas de note choisie : rien n'est affiché")
        assertEquals("Partiellement atteint", RemiseCopie.libelleNiveau("partiel"))
        assertEquals("Demande de délai envoyée, en attente de réponse.", RemiseCopie.libelleDelai(DelaiCopie("ouverte")))
        assertEquals("Délai accordé.", RemiseCopie.libelleDelai(DelaiCopie("acceptee")))
    }

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, { "jeton" }, appli = "android/1.0.0 (build 1)")

    @Test
    fun routes_appelees_et_corps_envoyes() = runTest {
        val remiseJson = """{"travail_id":"t1","eleve_id":"e","titre":"Fiche","rendu":"en_ligne","etat":"brouillon","echeance_jour":"2026-12-21","echeance_heure":"18:00:00","peut_deposer":true,"depots":[],"nb_depots":0}"""
        val accuse = """{"depot_id":"d","numero":1,"recu_jour":"2026-12-21","recu_heure":"17:42:05","nb_fichiers":0,"courant":true,"en_retard":false}"""
        val s = FauxServeur(
            mapOf(
                "GET /cahier/c3/agenda?du=2026-12-04&au=2027-01-15" to ReponseHttp(200, """{"eleve_id":"e","lignes":[{"genre":"travail","id":"t1","titre":"Fiche","jour":"2026-12-21","rendu":"en_ligne"}]}"""),
                "GET /cahier/c5/travaux/t1/remise" to ReponseHttp(200, remiseJson),
                "PUT /cahier/c5/travaux/t1/brouillon" to ReponseHttp(200, remiseJson),
                "POST /cahier/c5/travaux/t1/depot" to ReponseHttp(201, accuse),
                "POST /cahier/c5/travaux/t1/delai" to ReponseHttp(200, """{"id":"x","etat":"ouverte","message":"Panne","cree_le":"2026-12-21T16:00:00Z"}"""),
            ),
        )
        val c = client(s)
        val (du, au) = RemiseCopie.periode(LocalDate.of(2026, 12, 18))
        assertEquals("t1", RemiseCopie.aRendre(c.agendaRemises(du, au)).single().id)
        assertEquals("Fiche", c.remise("t1").titre)
        c.enregistrerBrouillon("t1", CorpsCopie("Début", null))
        assertEquals(1, c.deposerCopie("t1", CorpsCopie("Réponse", "Merci")).numero)
        assertEquals("ouverte", c.demanderDelai("t1", " Panne ").etat)
        val corps = s.recues.filter { it.methode != "GET" }.map { it.corps }
        assertEquals("""{"texte":"Début"}""", corps[0])
        assertEquals("""{"texte":"Réponse","commentaire":"Merci"}""", corps[1])
        assertEquals("""{"message":"Panne"}""", corps[2])
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        val id = "00000000-0000-0000-0000-000000000001"
        ContratModule.verifier(
            "remise_copie",
            mapOf(
                "agenda" to { c -> c.agendaRemises("2026-12-07", "2027-01-15") },
                "remise" to { c -> c.remise(id) },
                "remise_avec_retour" to { c -> c.remise(id) },
                "brouillon" to { c -> c.enregistrerBrouillon(id, CorpsCopie("Début", null)) },
                "depot" to { c -> c.deposerCopie(id, CorpsCopie("Réponse", null)) },
                "delai" to { c -> c.demanderDelai(id, "Panne de connexion") },
            ),
        )
    }
}
