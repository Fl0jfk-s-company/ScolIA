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
}
