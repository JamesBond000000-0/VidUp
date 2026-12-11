//! YouTube video categories, transcribed verbatim from .NET `Category`
//! (`VidUp.Business/Category.cs:16-53`): all 32 rows, including both
//! "Comedy" entries (Ids 23 and 34).

/// A YouTube video category (`Id`/`Name` in C#).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Category {
    pub id: i32,
    pub name: &'static str,
}

/// All 32 categories, in `Category.cs` declaration order.
pub const CATEGORIES: [Category; 32] = [
    Category {
        id: 1,
        name: "Film & Animation",
    },
    Category {
        id: 2,
        name: "Autos & Vehicles",
    },
    Category {
        id: 10,
        name: "Music",
    },
    Category {
        id: 15,
        name: "Pets & Animals",
    },
    Category {
        id: 17,
        name: "Sports",
    },
    Category {
        id: 18,
        name: "Short Movies",
    },
    Category {
        id: 19,
        name: "Travel & Events",
    },
    Category {
        id: 20,
        name: "Gaming",
    },
    Category {
        id: 21,
        name: "Videoblogging",
    },
    Category {
        id: 22,
        name: "People & Blogs",
    },
    Category {
        id: 23,
        name: "Comedy",
    },
    Category {
        id: 24,
        name: "Entertainment",
    },
    Category {
        id: 25,
        name: "News & Politics",
    },
    Category {
        id: 26,
        name: "Howto & Style",
    },
    Category {
        id: 27,
        name: "Education",
    },
    Category {
        id: 28,
        name: "Science & Technology",
    },
    Category {
        id: 29,
        name: "Nonprofits & Activism",
    },
    Category {
        id: 30,
        name: "Movies",
    },
    Category {
        id: 31,
        name: "Anime/Animation",
    },
    Category {
        id: 32,
        name: "Action/Adventure",
    },
    Category {
        id: 33,
        name: "Classics",
    },
    Category {
        id: 34,
        name: "Comedy",
    },
    Category {
        id: 35,
        name: "Documentary",
    },
    Category {
        id: 36,
        name: "Drama",
    },
    Category {
        id: 37,
        name: "Family",
    },
    Category {
        id: 38,
        name: "Foreign",
    },
    Category {
        id: 39,
        name: "Horror",
    },
    Category {
        id: 40,
        name: "Sci-Fi/Fantasy",
    },
    Category {
        id: 41,
        name: "Thriller",
    },
    Category {
        id: 42,
        name: "Shorts",
    },
    Category {
        id: 43,
        name: "Shows",
    },
    Category {
        id: 44,
        name: "Trailers",
    },
];

impl Category {
    /// The category with `id`, or `None` if `id` is not in the table
    /// (the table has gaps, e.g. Ids 3-9 do not exist).
    pub fn by_id(id: i32) -> Option<&'static Category> {
        CATEGORIES.iter().find(|category| category.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn by_id_24_is_entertainment() {
        // Verified against VidUp.Business/Category.cs:31 — new Category(24, "Entertainment").
        let category = Category::by_id(24).expect("id 24 exists");
        assert_eq!(category.id, 24);
        assert_eq!(category.name, "Entertainment");
    }

    #[test]
    fn by_id_unknown_is_none() {
        assert_eq!(Category::by_id(9999), None);
        assert_eq!(Category::by_id(0), None);
        assert_eq!(Category::by_id(3), None);
    }

    #[test]
    fn both_comedy_entries_exist() {
        let first = Category::by_id(23).expect("id 23 exists");
        let second = Category::by_id(34).expect("id 34 exists");
        assert_eq!(first.name, "Comedy");
        assert_eq!(second.name, "Comedy");
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn table_has_all_32_rows_verbatim() {
        // Transcribed from VidUp.Business/Category.cs:20-51.
        let expected: [(i32, &str); 32] = [
            (1, "Film & Animation"),
            (2, "Autos & Vehicles"),
            (10, "Music"),
            (15, "Pets & Animals"),
            (17, "Sports"),
            (18, "Short Movies"),
            (19, "Travel & Events"),
            (20, "Gaming"),
            (21, "Videoblogging"),
            (22, "People & Blogs"),
            (23, "Comedy"),
            (24, "Entertainment"),
            (25, "News & Politics"),
            (26, "Howto & Style"),
            (27, "Education"),
            (28, "Science & Technology"),
            (29, "Nonprofits & Activism"),
            (30, "Movies"),
            (31, "Anime/Animation"),
            (32, "Action/Adventure"),
            (33, "Classics"),
            (34, "Comedy"),
            (35, "Documentary"),
            (36, "Drama"),
            (37, "Family"),
            (38, "Foreign"),
            (39, "Horror"),
            (40, "Sci-Fi/Fantasy"),
            (41, "Thriller"),
            (42, "Shorts"),
            (43, "Shows"),
            (44, "Trailers"),
        ];
        assert_eq!(CATEGORIES.len(), 32);
        for (entry, &(id, name)) in CATEGORIES.iter().zip(expected.iter()) {
            assert_eq!((entry.id, entry.name), (id, name));
        }
    }
}
