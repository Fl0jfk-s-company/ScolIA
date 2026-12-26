package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertIs
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Fil du voyage, carte d'assistance, espace famille, suivi des signatures : requêtes émises et règles d'écran. */
class VoyagesGestesTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })
    private val photo = PhotoChoisie("photo.jpg", byteArrayOf(1, 2, 3))

    private fun corps(b: BrouillonPublication) = assertIs<PreparationPublication.Prete>(FilDuVoyage.preparer(b)).corps

    @Test
    fun une_nouvelle_photo_efface_ce_qui_etait_declare() {
        val coche = BrouillonPublication().avecPhoto(photo).bascule("e1").bascule("e2").bascule("e2")
        assertEquals(setOf("e1"), coche.visibles)
        assertTrue(coche.avecPhoto(photo).visibles.isEmpty())
        val aucun = coche.avecAucunEleve(true)
        assertTrue(aucun.visibles.isEmpty())
        assertFalse(aucun.avecPhoto(photo).aucunEleve)
        assertNull(coche.avecNature("depart").photo)
    }

    @Test
    fun une_photo_exige_des_eleves_coches_ou_la_declaration() {
        val b = BrouillonPublication().avecPhoto(photo)
        assertIs<PreparationPublication.Refus>(FilDuVoyage.preparer(b))
        assertEquals(listOf("e1"), corps(b.bascule("e1")).photos.single().eleves)
        val sans = corps(b.avecAucunEleve(true))
        assertTrue(sans.aucunEleveIdentifiable)
        assertTrue(sans.photos.single().eleves.isEmpty())
        assertIs<PreparationPublication.Refus>(FilDuVoyage.preparer(BrouillonPublication()))
        assertIs<PreparationPublication.Refus>(FilDuVoyage.preparer(BrouillonPublication("depart", "x".repeat(301))))
        val point = corps(BrouillonPublication("depart", "Partis."))
        assertEquals("point_de_situation" to "depart", point.type to point.naturePoint)
        assertFalse(point.aucunEleveIdentifiable)
    }

    @Test
    fun le_fil_se_lit_et_se_publie() = runTest {
        val s = FauxServeur(mapOf(
            "GET /voyages/s1/journal/publications" to ReponseHttp(200,
                """{"actif":true,"ferme_le":null,"delegues":[],"liens_actifs":0,"peut_publier":true,"publications":[
                   {"id":"j1","type":"point_de_situation","nature_point":"arrivee","texte":"Arrivés.","publiee_le":"2027-07-10T15:00:00Z","retiree":true,"photos":[],"photos_masquees":2}]}"""),
            "POST /voyages/s1/journal/publications" to ReponseHttp(201, "{}"),
        ))
        val f = client(s).filVoyage("s1")
        assertTrue(f.ouvert)
        assertEquals("Arrivée · 10/07/2027 à 17:00 · retirée", FilDuVoyage.titre(f.publications.single()))
        assertEquals("2 photo(s) non montrée(s) aux familles, faute de consentement.", FilDuVoyage.mentionMasquees(f.publications.single()))
        val c = corps(BrouillonPublication(texte = "Bonjour").avecPhoto(photo).avecAucunEleve(true))
        client(s).publierFilVoyage("s1", c, "k1")
        val envoi = s.recues.last()
        assertEquals("k1", envoi.entetes["Idempotency-Key"])
        assertEquals(
            """{"type":"message","texte":"Bonjour","aucun_eleve_identifiable":true,"photos":[{"nom":"photo.jpg","base64":"AQID","eleves":[]}]}""",
            envoi.corps,
        )
        assertEquals(FilDuVoyage.intention("s1", c), FilDuVoyage.intention("s1", c.copy()))
    }

    @Test
    fun la_carte_d_assistance_se_lit_et_se_depose() = runTest {
        val s = FauxServeur(mapOf(
            "GET /voyages/s1/carte-assistance" to ReponseHttp(200, """{"nom":null,"peut_deposer":true}"""),
            "PUT /voyages/s1/carte-assistance" to ReponseHttp(200, """{"nom":"carte.pdf","peut_deposer":true}"""),
        ))
        assertTrue(client(s).carteAssistance("s1").peutDeposer)
        assertEquals("carte.pdf", client(s).deposerCarteAssistance("s1", "carte.pdf", "%PDF-1".toByteArray()).nom)
        assertTrue(s.recues.last().corps!!.contains(""""mime_type":"application/pdf""""))
    }

    @Test
    fun les_fichiers_sont_reconnus_et_nommes() {
        assertEquals(NatureFichier.PDF, FichiersVoyage.nature("%PDF-1.7".toByteArray()))
        assertEquals(NatureFichier.IMAGE, FichiersVoyage.nature(byteArrayOf(0xFF.toByte(), 0xD8.toByte(), 0)))
        assertEquals(NatureFichier.AUTRE, FichiersVoyage.nature("PK..".toByteArray()))
        assertEquals("Fiche santé.jpg", FichiersVoyage.nomDepot("Fiche santé.HEIC", "ticket-1.jpg"))
        assertEquals("document.pdf", FichiersVoyage.nomDepot(null, "ticket-1.pdf"))
    }

    @Test
    fun la_page_de_la_famille_decode_et_la_reponse_ne_change_que_le_champ_envoye() = runTest {
        val s = FauxServeur(mapOf(
            "GET /voyages-familles/s1" to ReponseHttp(200,
                """{"sortie_id":"s1","titre":"Rome","debut":"2027-07-10T06:00:00Z","fin":"2027-07-14T18:00:00Z","lieu":null,"point_rendez_vous":"Parking",
                   "consignes_transport":null,"prix_centimes":1250,"paiement_modalites":null,"etapes":[{"debut":"2027-07-11T08:00:00Z","lieu":"Forum"}],
                   "info":{"programme":"Visites","valise":null,"argent_prevoir":"","demander_panier":true,"demander_telephone":true},
                   "pieces":[{"id":"pc1","libelle":"Carte vitale","consigne":null,"date_limite":"2027-06-01"}],
                   "enfants":[{"participant_id":"p1","prenom":"Léa","peut_repondre":true,"panier":null,"telephone":null,
                     "depots":[{"id":"d1","piece_id":"pc1","nom":null,"depose_le":"2027-05-01T10:00:00Z"}]}],"reponses_ouvertes":true}"""),
            "PUT /voyages-familles/s1/enfants/p1/reponse" to ReponseHttp(204, ""),
            "PUT /voyages-familles/s1/enfants/p1/pieces/pc1" to ReponseHttp(204, ""),
        ))
        val p = client(s).pageSortieFamille("s1")
        assertEquals("Du 10/07/2027 à 08:00 au 14/07/2027 à 20:00", EspaceFamilleSortie.informations(p).first())
        assertTrue("Participation demandée : 12,50 €" in EspaceFamilleSortie.informations(p))
        assertEquals(listOf("Programme" to "Visites"), EspaceFamilleSortie.textesOrganisateur(p.info))
        assertEquals("Reçu le 01/05/2027 à 12:00", EspaceFamilleSortie.etatPiece(EspaceFamilleSortie.depot(p.enfants[0], "pc1")))
        assertEquals("Pour le 01/06/2027", EspaceFamilleSortie.dateLimite(p.pieces[0]))
        client(s).repondreSortie("s1", "p1", ReponseSortieBody(telephone = ""))
        assertEquals("""{"telephone":""}""", s.recues.last().corps)
        client(s).deposerPieceSortie("s1", "p1", "pc1", "a.jpg", byteArrayOf(1, 2, 3))
        assertEquals("""{"nom":"a.jpg","contenu_base64":"AQID"}""", s.recues.last().corps)
    }

    @Test
    fun le_suivi_se_filtre_et_la_relance_porte_la_confirmation() = runTest {
        val s = FauxServeur(mapOf(
            "GET /voyages/s1/exigences" to ReponseHttp(200,
                """{"campagne":{"statut":"ouverte","avec_image":true},"codes":[],"manquants":1,"bloques":1,"prets":1,"lignes":[
                   {"participant_id":"p1","nom":"Durand","prenom":"Léa","classe":"3A","etat":"bloque","manque":true,
                    "cellules":[{"code":"autorisation_participation","etat":"refusee","bloquante":true},{"code":"droit_image","etat":"a_revoir","bloquante":false}]},
                   {"participant_id":"p2","nom":"Martin","prenom":"Tom","classe":null,"etat":"pret","manque":false,"cellules":[]}]}"""),
            "GET /voyages/s1/relance/apercu" to ReponseHttp(200, """{"destinataires_comptes":2,"destinataires_sans_compte":1,"participants_concernes":1}"""),
            "POST /voyages/s1/relance" to ReponseHttp(200, """{"destinataires_comptes":2,"destinataires_sans_compte":1,"participants_concernes":1}"""),
        ))
        val v = client(s).suiviSignatures("s1")
        assertTrue(Signatures.relancePossible(v))
        assertEquals("2 élève(s), 1 dossier(s) incomplet(s), 1 refus.", Signatures.resume(v))
        Signatures.FILTRES.filter { it.first !in listOf("tous", "prets") }.forEach { (code, _) ->
            assertEquals(listOf("p1"), v.lignes.filter { Signatures.garder(it, code) }.map { it.participantId }, code)
        }
        assertEquals(listOf("p2"), v.lignes.filter { Signatures.garder(it, "prets") }.map { it.participantId })
        assertEquals("Autorisation refusée, Image à revoir · bloqué", Signatures.detail(v.lignes[0]))
        assertEquals(
            "1 élève(s) sans autorisation : 2 compte(s) recevront la relance.\n1 responsable(s) sans compte : à relancer par courrier.",
            Signatures.texteApercu(client(s).apercuRelanceVoyage("s1")),
        )
        client(s).relancerVoyage("s1")
        assertEquals("""{"confirme":true}""", s.recues.last().corps)
    }
}
