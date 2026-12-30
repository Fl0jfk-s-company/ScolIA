package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Réinscription des familles (inscriptions, socle 3). */
class ReinscriptionTest {
    private fun me(role: String) = Me("u", "x@y.fr", "e", role, null, 1, "complete", "passkey", "mobile", false)

    private fun dossier(statut: String = "brouillon", actions: List<String> = listOf("confirmer", "annoncer_depart")) = DossierReinscription(
        id = "d1", campagneLibelle = "Réinscription 2027-2028", statut = statut, eleve = EleveReinscription("Granger", "Hermione", "demi_pension"),
        pieces = listOf(
            PieceReinscription("assurance", "Attestation d'assurance", true, "attendue"),
            PieceReinscription("photo", "Photo d'identité", true, "refusee", "Photo floue"),
            PieceReinscription("cantine", "Fiche cantine", false, "attendue"),
            PieceReinscription("livret", "Livret de famille", true, "acceptee"),
        ),
        actions = actions, reference = "REI-2026-0042", echeanceFamille = "2027-05-31",
    )

    @Test
    fun module_pour_la_famille_seulement() {
        assertTrue(Capacites.espacePour(me("parent"), emptyList()).contient(Reinscription.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("absences.lire", "mes_classes"))).contient(Reinscription.MODULE))
        assertFalse(Capacites.espacePour(me("eleve"), emptyList()).contient(Reinscription.MODULE))
    }

    @Test
    fun textes_en_clair() {
        val d = dossier()
        assertEquals("Hermione Granger", Reinscription.titre(d))
        assertEquals("Réinscription 2027-2028 · À confirmer · REI-2026-0042", Reinscription.detail(d))
        assertEquals("À confirmer avant le 31/05/2027", Reinscription.echeance(d))
        assertNull(Reinscription.echeance(d.copy(echeanceFamille = null)))
        assertEquals(listOf("Attestation d'assurance", "Photo d'identité (refusée : Photo floue)"), Reinscription.piecesAttendues(d))
        assertEquals("Réinscription validée", Reinscription.libelleStatut("validee"))
        assertEquals("Départ annoncé", Reinscription.libelleStatut("non_reinscription_famille"))
        assertEquals("En cours", Reinscription.libelleStatut("inconnu"))
        assertEquals("Demi-pensionnaire", Reinscription.libelleRegime("demi_pension"))
        assertEquals("Non précisé", Reinscription.libelleRegime(null))
    }

    @Test
    fun gestes_selon_les_actions_du_serveur() {
        assertTrue(Reinscription.peutConfirmer(dossier()))
        assertTrue(Reinscription.peutAnnoncerDepart(dossier()))
        assertFalse(Reinscription.peutConfirmer(dossier("validee", emptyList())))
        assertFalse(Reinscription.peutAnnoncerDepart(dossier("validee", emptyList())))
        assertTrue(Reinscription.peutAnnulerDepart(dossier("non_reinscription_famille", listOf("annuler_depart"))))
        assertFalse(Reinscription.peutAnnulerDepart(dossier()))
        assertEquals("Confirmer la réinscription de Hermione Granger en régime « Interne » ? L'établissement en sera informé.", Reinscription.confirmation(dossier(), "interne"))
        assertEquals("Confirmer la réinscription de Hermione Granger ? L'établissement en sera informé.", Reinscription.confirmation(dossier(), null))
        assertEquals("reinscription-confirmer:d1:-", Reinscription.intentionConfirmer("d1", null))
    }

    @Test
    fun saisie_du_depart_validee_avant_envoi() {
        assertNull(Reinscription.motif("   "))
        assertNull(Reinscription.motif("x".repeat(1001)))
        assertEquals("Déménagement", Reinscription.motif("  Déménagement "))
        assertEquals("Dites en quelques mots pourquoi.", Reinscription.erreurMotif(" "))
        assertNull(Reinscription.erreurMotif("Déménagement"))
        assertEquals("2027-07-05", Reinscription.dateIso("05/07/2027"))
        assertNull(Reinscription.dateIso("31/02/2027"), "une date impossible est refusée")
        assertTrue(Reinscription.dateValide(""))
        assertFalse(Reinscription.dateValide("demain"))
        assertNotNull(Reinscription.erreurDate("demain"))
        assertEquals(CorpsDepart("Déménagement", "2027-07-05"), Reinscription.corpsDepart("Déménagement", "05/07/2027"))
        assertEquals(CorpsDepart("Déménagement", null), Reinscription.corpsDepart("Déménagement", ""))
        assertNull(Reinscription.corpsDepart("", ""))
        assertNull(Reinscription.corpsDepart("Déménagement", "31/02/2027"))
        assertEquals("reinscription-depart:d1:2027-07-05|Déménagement", Reinscription.intentionDepart(CorpsDepart("Déménagement", "2027-07-05"), "d1"))
    }

    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, { "jeton" }, appli = "android/1.0.0 (build 1)")

    @Test
    fun routes_appelees_et_corps_envoyes() = runTest {
        val dossierJson = """{"id":"d1","campagne_id":"c","campagne_libelle":"Réinscription 2027-2028","nature":"reinscription","statut":"deposee","eleve":{"nom":"Granger","prenom":"Hermione","regime_demande":"interne"},"eleve_id":"e1","responsables":[],"pieces":[],"suivi":[],"actions":["confirmer"],"etat":"deposee","reference":"REI-1"}"""
        val s = FauxServeur(
            mapOf(
                "GET /inscriptions/famille/reinscriptions" to ReponseHttp(200, "[$dossierJson]"),
                "POST /inscriptions/famille/reinscriptions/d1/confirmer" to ReponseHttp(200, dossierJson),
                "POST /inscriptions/famille/reinscriptions/d1/depart" to ReponseHttp(200, dossierJson.replace("deposee", "non_reinscription_famille")),
            ),
        )
        val c = client(s)
        assertEquals("d1", c.reinscriptions().single().id)
        c.confirmerReinscription("d1", "interne")
        c.confirmerReinscription("d1", null)
        c.annoncerDepart("d1", CorpsDepart("Déménagement", null))
        val posts = s.recues.filter { it.methode == "POST" }.map { it.corps }
        assertEquals("""{"regime":"interne"}""", posts[0])
        assertEquals("{}", posts[1], "sans régime, rien n'est envoyé : le serveur garde l'actuel")
        assertEquals("""{"motif":"Déménagement"}""", posts[2])
    }

    @Test
    fun fixtures_du_contrat_decodees_par_le_vrai_client() = runTest {
        ContratModule.verifier(
            "reinscription",
            mapOf(
                "liste" to { c -> c.reinscriptions() },
                "confirmer" to { c -> c.confirmerReinscription("00000000-0000-0000-0000-000000000001", "demi_pension") },
                "depart" to { c -> c.annoncerDepart("00000000-0000-0000-0000-000000000001", CorpsDepart("Déménagement", "2027-07-05")) },
                "pieces" to { c -> c.piecesReinscription("00000000-0000-0000-0000-000000000001") },
                "deposer" to { c -> c.deposerPieceReinscription("00000000-0000-0000-0000-000000000001", "assurance", DepotFichiers(listOf("AQID"))) },
            ),
        )
    }

    @Test
    fun depotDePieces() {
        val p = PieceADeposer(code = "assurance", statut = "refusee", motifRefus = "Illisible")
        assertEquals("Refusée : Illisible", Reinscription.etatPiece(p))
        assertEquals(true, Reinscription.aDeposer(p))
        assertEquals(false, Reinscription.aDeposer(p.copy(statut = "acceptee")))
        assertEquals(null, Reinscription.corpsDepot(emptyList()))
        assertEquals("10 pages au plus.", Reinscription.erreurPages(List(11) { byteArrayOf(1) }))
        assertEquals(listOf("AQID"), Reinscription.corpsDepot(listOf(byteArrayOf(1, 2, 3)))?.fichiers)
        assertEquals(null, Reinscription.corpsDepot(listOf(ByteArray(Reinscription.OCTETS_MAX + 1))))
    }
}
