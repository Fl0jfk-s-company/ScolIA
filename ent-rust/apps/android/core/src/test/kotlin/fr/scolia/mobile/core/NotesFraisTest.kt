package fr.scolia.mobile.core

import kotlinx.coroutines.test.runTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

/** Notes de frais mobile (socle 48, CG6b ; CG-M1) : décodage du JSON du serveur, requêtes émises, règles d'écran, droits. */
class NotesFraisTest {
    private fun client(s: FauxServeur) = ApiClient(FauxServeur.BASE, s, jeton = { "jeton" }, nouvelleCle = { "cle-neuve" })

    private val note = """{"id":"n1","numero":"NF-2026-00001","agent_user_id":"u","objet":"Colloque","etat":"brouillon","total_ht_centimes":2000,"total_tva_centimes":400,"total_ttc_centimes":2400,"nb_lignes":1,"cree_le":"2026-12-05T08:00:00Z"}"""
    private val detail = """{"note":$note,"lignes":[{"id":"l1","ordre":1,"date_depense":"2026-12-05","nature":"repas","libelle":"Déjeuner","montant_ht_centimes":2000,"tva_bp":2000,"montant_tva_centimes":400,"montant_ttc_centimes":2400,"compte_numero":"625600","justificatif_objet_id":"o1"}],"decisions":[],"alertes":[]}"""

    @Test
    fun le_depot_du_justificatif_part_en_base64_et_rend_l_identifiant() = runTest {
        val s = FauxServeur(mapOf(
            "POST /comptabilite/notes-frais/justificatifs" to ReponseHttp(201, """{"objet_id":"o1","nom":"ticket.jpg","mime":"image/jpeg","taille_octets":3}"""),
            "POST /comptabilite/notes-frais" to ReponseHttp(201, detail),
            "POST /comptabilite/notes-frais/n1/soumettre" to ReponseHttp(200, detail),
            "GET /comptabilite/notes-frais/n1/lignes/l1/justificatif/lien" to ReponseHttp(200, """{"url":"/objets/x?sig=1","expires_at":1}"""),
        ))
        val c = client(s)
        val r = c.deposerJustificatif("ticket.jpg", byteArrayOf(1, 2, 3), "k1")
        assertEquals("o1", r.objetId)
        assertTrue(s.recues.last().corps!!.contains("\"contenu_base64\":\"AQID\""))
        val corps = NotesFrais.corps("Colloque", "2026-12-05", "repas", "Déjeuner", "24,00", "20", r.objetId, "2026-12-19")!!
        val d = c.creerNoteFrais(corps, "k2")
        assertTrue(s.recues.last().corps!!.contains("\"justificatif_objet_id\":\"o1\""))
        assertTrue(s.recues.last().corps!!.contains("\"tva_bp\":2000"))
        assertTrue(NotesFrais.justificatifsComplets(d))
        assertEquals("n1", c.soumettreNoteFrais("n1", "k3").note.id)
        assertEquals("/objets/x?sig=1", c.lienJustificatif("n1", "l1").url)
    }

    @Test
    fun la_saisie_est_validee_avant_envoi() {
        fun corps(montant: String = "24", date: String = "2026-12-05", just: String? = "o1", nature: String = "repas") =
            NotesFrais.corps("Objet", date, nature, "Libellé", montant, "", just, "2026-12-19")
        assertNotNull(corps())
        assertNull(corps(montant = "0"))
        assertNull(corps(montant = "12,345"))
        assertNull(corps(date = "2027-01-01"))
        assertNull(corps(just = null))
        assertNull(corps(nature = "kilometrique"))
        assertEquals(1250L, NotesFrais.centimes("12,5"))
        assertEquals("12,50 €", NotesFrais.euros(1250))
        assertEquals(550, NotesFrais.tvaBp("5,5"))
        assertEquals(0, NotesFrais.tvaBp(""))
        assertNull(NotesFrais.tvaBp("abc"))
    }

    @Test
    fun les_photos_sont_reduites_sans_agrandissement() {
        assertEquals(2000 to 1500, NotesFrais.dimensionsReduites(4000, 3000))
        assertEquals(1500 to 2000, NotesFrais.dimensionsReduites(3000, 4000))
        assertEquals(800 to 600, NotesFrais.dimensionsReduites(800, 600))
        assertTrue(NotesFrais.envoyable(1))
        assertFalse(NotesFrais.envoyable(0))
        assertFalse(NotesFrais.envoyable(NotesFrais.MAX_OCTETS + 1))
        assertEquals("ticket-1.jpg", NotesFrais.nomJustificatif("1", "JPG"))
        assertEquals("ticket-1.jpg", NotesFrais.nomJustificatif("1", "../"))
    }

    @Test
    fun l_adresse_du_justificatif_peut_etre_relative() {
        assertEquals("https://x.fr/objets/a?s=1", NotesFrais.adresseAbsolue("https://x.fr/", "/objets/a?s=1"))
        assertEquals("https://s3.fr/a", NotesFrais.adresseAbsolue("https://x.fr", "https://s3.fr/a"))
    }

    @Test
    fun les_notes_se_montrent_selon_les_droits() {
        fun me(role: String) = Me("u1", "x@y.fr", "e1", role, null)
        assertTrue(Capacites.espacePour(me("prof"), listOf(Droit("achats.demander", "etablissement"))).contient(NotesFrais.MODULE))
        assertTrue(Capacites.espacePour(me("direction"), listOf(Droit("achats.valider", "etablissement"))).contient(NotesFrais.MODULE))
        assertFalse(Capacites.espacePour(me("prof"), listOf(Droit("absences.lire", "mes_classes"))).contient(NotesFrais.MODULE))
        assertFalse(Capacites.espacePour(me("parent"), emptyList()).contient(NotesFrais.MODULE))
    }

    @Test
    fun les_notes_a_agir_passent_en_premier() {
        fun n(id: String, etat: String) = NoteFrais(id, id, "o", etat)
        assertEquals(listOf("b", "a", "c"), NotesFrais.ordonner(listOf(n("a", "brouillon"), n("b", "a_completer"), n("c", "payee"))).map { it.id }.let { listOf(it[0], it[1], it[2]) })
        assertTrue(NotesFrais.soumettable(n("a", "brouillon")))
        assertFalse(NotesFrais.soumettable(n("a", "soumise")))
        assertTrue(NotesFrais.decidable(n("a", "soumise")))
    }

    private val detailMixte = """{"note":$note,"lignes":[
        {"id":"l1","ordre":1,"date_depense":"2026-12-05","nature":"repas","libelle":"Déjeuner","montant_ht_centimes":2000,"tva_bp":2000,"montant_tva_centimes":400,"montant_ttc_centimes":2400,"compte_numero":"625600","justificatif_objet_id":"o1"},
        {"id":"l2","ordre":2,"date_depense":"2026-12-05","nature":"transport","libelle":"Train","montant_ht_centimes":4000,"tva_bp":1000,"montant_tva_centimes":400,"montant_ttc_centimes":4400,"compte_numero":"625100"},
        {"id":"l3","ordre":3,"date_depense":"2026-12-06","nature":"kilometrique","libelle":"Visite","montant_ht_centimes":5000,"tva_bp":0,"montant_tva_centimes":0,"montant_ttc_centimes":5000,"compte_numero":"625100","trajet":"Rouen - Caen","distance_km":120,"cv_fiscaux":5,"cumul_avant_km":0}
        ],"decisions":[],"alertes":[]}"""

    @Test
    fun une_note_peut_porter_plusieurs_depenses_et_un_trajet() = runTest {
        val s = FauxServeur(mapOf("POST /comptabilite/notes-frais" to ReponseHttp(201, detailMixte)))
        val depense = NotesFrais.ligneDepense("2026-12-05", "repas", "Déjeuner", "24", "20", "o1", "2026-12-19")!!
        val trajet = NotesFrais.ligneTrajet("2026-12-06", "Visite", "Rouen - Caen", "120", "5", "2026-12-19")!!
        val corps = NotesFrais.note("Mission", listOf(depense, trajet))!!
        val d = client(s).creerNoteFrais(corps, "k1")
        val envoye = s.recues.last().corps!!
        assertTrue(envoye.contains("\"distance_km\":120"))
        assertTrue(envoye.contains("\"cv_fiscaux\":5"))
        assertTrue(envoye.contains("\"nature\":\"kilometrique\""))
        // Un trajet n'envoie ni montant ni pièce : le barème décide.
        assertFalse(envoye.substringAfter("kilometrique").contains("montant_ttc_centimes"))
        assertEquals(3, d.lignes.size)
        assertEquals(120, d.lignes[2].distanceKm)
        assertEquals(2400L, NotesFrais.totalDepenses(corps.lignes))
        assertTrue(NotesFrais.justificatifsComplets(d.copy(lignes = d.lignes.filter { it.id != "l2" })))
        assertFalse(NotesFrais.justificatifsComplets(d))
        assertTrue(NotesFrais.ligne(d.lignes[2]).contains("120 km, 5 CV"))
        assertFalse(NotesFrais.ligne(d.lignes[2]).contains("justificatif"))
    }

    @Test
    fun le_trajet_est_valide_avant_envoi() {
        fun t(date: String = "2026-12-06", lib: String = "Visite", trajet: String = "Rouen - Caen", km: String = "120", cv: String = "5") =
            NotesFrais.ligneTrajet(date, lib, trajet, km, cv, "2026-12-19")
        assertNotNull(t())
        assertNull(t(km = "0"))
        assertNull(t(km = "5001"))
        assertNull(t(km = "12,5"))
        assertNull(t(cv = "0"))
        assertNull(t(cv = "51"))
        assertNull(t(trajet = " "))
        assertNull(t(date = "2027-01-01"))
        assertNull(t(lib = ""))
        assertNull(NotesFrais.note("Objet", emptyList()))
        assertNull(NotesFrais.note(" ", listOf(t()!!)))
        // Corriger la date ou la puissance après une coupure est un autre envoi ; le même contenu garde sa clé.
        fun cle(l: LigneNoteFraisBody?) = NotesFrais.intentionModifier("n1", listOf(l!!))
        assertEquals(cle(t()), cle(t()))
        assertEquals(3, setOf(cle(t()), cle(t(date = "2026-12-07")), cle(t(cv = "6"))).size)
    }

    @Test
    fun la_piece_se_joint_a_la_bonne_ligne_d_une_note_ouverte() = runTest {
        val s = FauxServeur(mapOf("PUT /comptabilite/notes-frais/n1" to ReponseHttp(200, detailMixte)))
        val d = client(s).decoder(detailMixte, NoteFraisDetail.serializer())
        assertTrue(NotesFrais.piecePossible(d.note, d.lignes[1]))
        assertFalse(NotesFrais.piecePossible(d.note, d.lignes[0]))
        assertFalse(NotesFrais.piecePossible(d.note, d.lignes[2]))
        assertFalse(NotesFrais.piecePossible(d.note.copy(etat = "soumise"), d.lignes[1]))
        val lignes = NotesFrais.avecPiece(d.lignes, "l2", "o2")
        assertEquals(listOf("o1", "o2", null), lignes.map { it.justificatifObjetId })
        assertEquals(4400L, lignes[1].montantTtcCentimes)
        assertEquals(1000, lignes[1].tvaBp)
        assertNull(lignes[2].montantTtcCentimes)
        assertEquals(120, lignes[2].distanceKm)
        // La pièce jointe à un trajet sur le web n'est pas effacée par le remplacement des lignes.
        val peage = d.lignes[2].copy(justificatifObjetId = "o9")
        assertEquals("o9", NotesFrais.lignesEnCorps(listOf(peage))[0].justificatifObjetId)
        client(s).modifierNoteFrais("n1", lignes, "k9")
        val envoye = s.recues.last()
        assertEquals("PUT", envoye.methode)
        assertTrue(envoye.corps!!.contains("\"justificatif_objet_id\":\"o2\""))
        assertTrue(NotesFrais.avecLigne(d.lignes, NotesFrais.ligneDepense("2026-12-05", "autre", "Colle", "3", "", "o3", "2026-12-19")!!)!!.size == 4)
    }

    @Test
    fun l_estimation_du_trajet_passe_par_le_bareme_du_serveur() = runTest {
        val s = FauxServeur(mapOf("GET /comptabilite/notes-frais/bareme/estimer?date=2026-12-06&distance_km=120&cv_fiscaux=5" to
            ReponseHttp(200, """{"annee":2026,"distance_km":120,"cv_fiscaux":5,"cumul_avant_km":300,"indemnite_centimes":6000}""")))
        val e = client(s).estimerKm("2026-12-06", 120, 5)
        assertEquals(6000L, e.indemniteCentimes)
        assertEquals(300, e.cumulAvantKm)
    }
}
