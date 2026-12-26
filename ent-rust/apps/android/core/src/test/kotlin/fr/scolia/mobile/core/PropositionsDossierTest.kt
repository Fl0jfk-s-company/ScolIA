package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Corriger le dossier de mon enfant : champs, saisie, requêtes, libellés, droits, contrat. */
class PropositionsDossierTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private val champs = """[
      {"code":"nom_usage","libelle":"Nom d'usage","piece_requise":false,"sensible":false},
      {"code":"date_naissance","libelle":"Date de naissance","piece_requise":true,"sensible":false},
      {"code":"prenoms","libelle":"Prénoms","piece_requise":false,"sensible":true}]"""

    private val liste = """[
      {"id":"p1","statut":"refusee","cree_le":"2026-11-02T10:00:00Z","decision_code":"valeur_incorrecte","decision_motif":"Voir l'acte.","champs":[{"champ":"nom_usage","propose":"Dupont"}]},
      {"id":"p2","statut":"en_attente","cree_le":"2026-12-20T10:00:00Z","champs":[{"champ":"prenoms","propose":["Léa","Marie"]}]}]"""

    @Test
    fun champs_demandables_sans_piece() = runTest {
        val s = FauxServeur(mapOf("GET /eleves/e1/propositions/champs" to ReponseHttp(200, champs)))
        val l = PropositionsDossier.demandables(client(s).champsSignalables("e1"))
        assertEquals(listOf("nom_usage", "prenoms"), l.map { it.code })  // sans pièce, par libellé
    }

    @Test
    fun saisie_par_forme() {
        assertEquals("Indiquez la nouvelle valeur.", PropositionsDossier.valeur("nom_usage", "  ").second)
        assertEquals(JsonPrimitive("Martin"), PropositionsDossier.valeur("nom_usage", " Martin ").first)
        assertEquals("Indiquez une date valide (AAAA-MM-JJ).", PropositionsDossier.valeur("date_naissance", "2025-02-30").second)
        assertEquals("Indiquez une date valide (AAAA-MM-JJ).", PropositionsDossier.valeur("date_naissance", "30/09/2012").second)
        assertEquals(JsonPrimitive("2024-02-29"), PropositionsDossier.valeur("date_naissance", "2024-02-29").first)
        assertEquals(JsonPrimitive("F"), PropositionsDossier.valeur("sexe", "F").first)
        assertEquals("Choisissez « Masculin » ou « Féminin ».", PropositionsDossier.valeur("sexe", "X").second)
        assertEquals(JsonArray(listOf(JsonPrimitive("Léa"), JsonPrimitive("Marie"))), PropositionsDossier.valeur("prenoms", "Léa, Marie, ").first)
        assertEquals("Indiquez au moins un prénom.", PropositionsDossier.valeur("prenoms", " , ").second)
        assertEquals("La valeur ne peut pas dépasser 200 caractères.", PropositionsDossier.valeur("nom_usage", "a".repeat(201)).second)
        assertEquals(PropositionsDossier.Forme.EMAIL, PropositionsDossier.forme("email_eleve"))
        assertEquals(PropositionsDossier.Forme.TEL, PropositionsDossier.forme("mobile_eleve"))
        assertNull(PropositionsDossier.aide("nom_usage"))
    }

    @Test
    fun liste_tri_et_libelles() = runTest {
        val s = FauxServeur(mapOf("GET /eleves/e1/propositions" to ReponseHttp(200, liste)))
        val l = PropositionsDossier.trier(client(s).mesPropositionsDossier("e1"))
        assertEquals(listOf("p2", "p1"), l.map { it.id })  // en attente d'abord
        val libelles = mapOf("prenoms" to "Prénoms", "nom_usage" to "Nom d'usage")
        assertEquals("Prénoms", PropositionsDossier.titre(l[0], libelles))
        assertEquals("En attente de décision · valeur proposée : Léa, Marie", PropositionsDossier.detail(l[0]))
        assertEquals("Refusée · valeur proposée : Dupont", PropositionsDossier.detail(l[1]))
        assertEquals("La valeur proposée n'a pas pu être retenue. Voir l'acte.", PropositionsDossier.precision(l[1]))
        assertTrue(PropositionsDossier.retirable(l[0]))
        assertFalse(PropositionsDossier.retirable(l[1]))
    }

    @Test
    fun proposer_et_retirer() = runTest {
        val s = FauxServeur(
            mapOf(
                "POST /eleves/e1/propositions" to ReponseHttp(201, """{"en_attente":{"id":"p3","statut":"en_attente","champs":[]},"champs_identiques":[],"raisons_non_auto":[]}"""),
                "POST /eleves/propositions/p3/retrait" to ReponseHttp(204, ""),
            ),
        )
        val c = PropositionsDossier.corps("nom_usage", JsonPrimitive("Martin"), " Merci ")
        val r = client(s).proposerCorrection("e1", c, "k1")
        assertEquals("""{"champs":{"nom_usage":"Martin"},"commentaire":"Merci"}""", s.recues.last().corps)
        assertEquals("Votre demande est transmise au secrétariat. Vous verrez sa décision ici.", PropositionsDossier.messageDepot(r))
        assertEquals("Votre demande n'a rien changé : la fiche contient déjà cette valeur.", PropositionsDossier.messageDepot(ResultatDepotProposition()))
        client(s).retirerProposition("p3", "k2")
        assertEquals("POST", s.recues.last().methode)
        assertTrue(PropositionsDossier.intention("e1", c).startsWith(PropositionsDossier.famille("e1")))
        assertEquals("retrait-proposition:p3", PropositionsDossier.intentionRetrait("p3"))
    }

    @Test
    fun le_module_se_montre_aux_familles_et_aux_eleves() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(PropositionsDossier.MODULE))
        assertTrue(Capacites.espacePour(me("eleve"), emptyList()).contient(PropositionsDossier.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), emptyList()).contient(PropositionsDossier.MODULE))
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "propositions_dossier",
            mapOf(
                "champs" to { c -> c.champsSignalables("e1") },
                "liste" to { c -> c.mesPropositionsDossier("e1") },
                "proposer" to { c -> c.proposerCorrection("e1", PropositionsDossier.corps("nom_usage", JsonPrimitive("Martin"), "")) },
                "retirer" to { c -> c.retirerProposition("p1") },
            ),
        )
    }
}
